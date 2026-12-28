//! Scopes of one frame of the cut: the editing engine draws the frame and `FFmpeg`'s own `waveform`, `vectorscope`
//! and `histogram` filters read it (<https://ffmpeg.org/ffmpeg-filters.html#waveform-1>,
//! <https://ffmpeg.org/ffmpeg-filters.html#vectorscope>, <https://ffmpeg.org/ffmpeg-filters.html#histogram>). The
//! answer is a PNG, shown by its address.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use axum::extract::{Path as Segments, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use cutroom_core::id::{safe_segment, timeline_version};
use cutroom_engine::ClientError;
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;
use tokio::sync::{Semaphore, SemaphorePermit};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::state::AppState;

/// Scopes drawn at once: each holds the engine's picture lane and one `FFmpeg`.
static DRAWING: Semaphore = Semaphore::const_new(2);
/// How long a call waits for its turn before it is told to try again.
const TURN_WAIT: Duration = Duration::from_secs(10);
/// How long `FFmpeg` may take over one frame.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(5);
/// The engine may have to render the frame first.
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// The engine's frame at 640 px is far smaller.
const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// The route, with its full `/api` path.
pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(scopes))
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Waveform,
    Parade,
    Vectorscope,
    Histogram,
}

impl Kind {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "waveform" => Some(Self::Waveform),
            "parade" => Some(Self::Parade),
            "vectorscope" => Some(Self::Vectorscope),
            "histogram" => Some(Self::Histogram),
            _ => None,
        }
    }

    /// The filter graph. The parade is scaled down first, as it sets three pictures side by side.
    const fn filter(self) -> &'static str {
        match self {
            Self::Waveform => {
                "scale='min(640,iw)':-2,format=gray,waveform=mode=column:components=1:intensity=0.1:graticule=green"
            }
            Self::Parade => {
                "scale='min(320,iw)':-2,format=gbrp,\
                 waveform=mode=column:display=parade:components=7:intensity=0.1:graticule=green"
            }
            Self::Vectorscope => "format=yuv444p,vectorscope=mode=color3:graticule=green:flags=name",
            Self::Histogram => "format=gbrp,histogram=display_mode=stack:levels_mode=logarithmic",
        }
    }
}

#[derive(Debug, Deserialize)]
struct ScopesQuery {
    version: Option<String>,
    t: Option<String>,
    kind: Option<String>,
}

async fn turn(slots: &Semaphore) -> ApiResult<SemaphorePermit<'_>> {
    let busy = || ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "busy", "Other scopes are being drawn.");
    // The semaphore is never closed, so only the wait can fail.
    tokio::time::timeout(TURN_WAIT, slots.acquire()).await.map_err(|_| busy())?.map_err(|_| busy())
}

fn engine_refused(error: ClientError) -> ApiError {
    match error {
        ClientError::NotReady => ApiError::engine_starting(),
        ClientError::Status { status: 404, .. } => ApiError::not_found("project or timeline version"),
        ClientError::Status { status: 400, code, message } => {
            let code = if code.as_deref() == Some("outside_timeline") { "outside_timeline" } else { "invalid" };
            ApiError::new(StatusCode::BAD_REQUEST, code, message)
        }
        other => {
            tracing::warn!(error = %other, "no frame for the scopes");
            ApiError::new(StatusCode::BAD_GATEWAY, "engine_failed", "The editing engine could not draw the frame.")
        }
    }
}

/// The engine's still of the cut `version` at `at` seconds.
async fn still(state: &AppState, project: &str, version: &str, at: f64) -> ApiResult<Vec<u8>> {
    let head: Value = state
        .engine_client
        .call(Method::GET, &format!("/projects/{project}?view=header"), None, HEADER_TIMEOUT)
        .await
        .map_err(engine_refused)?;
    let fps = head["project"]["settings"]["fps"]
        .as_f64()
        .filter(|fps| fps.is_finite() && *fps > 0.0)
        .ok_or_else(|| ApiError::internal(&"the engine gave no frame rate"))?;
    // The same rounding as the page's own stills (`cutStillUrl`).
    let frame = (at * fps + 1e-7).floor();
    let path = format!("/projects/{project}/versions/{version}/frame?frame={frame}&w=640");
    let mut answer = state.engine_client.stream(&path, FRAME_TIMEOUT).await.map_err(engine_refused)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(|e| engine_refused(e.into()))? {
        if bytes.len() + chunk.len() > MAX_FRAME_BYTES {
            return Err(engine_refused(ClientError::NotReady));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Runs `filter` over `picture` and gives the PNG. Both pipes are served at once, and `FFmpeg` is killed when the
/// time is up or the caller goes away.
async fn draw(ffmpeg: &Path, filter: &str, picture: Vec<u8>, limit: Duration) -> ApiResult<Vec<u8>> {
    let mut child = Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-protocol_whitelist", "pipe", "-i", "pipe:0", "-vf", filter])
        .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| ApiError::internal(&format!("ffmpeg could not be started: {e}")))?;
    let stdin = child.stdin.take();
    let feed = async move {
        // A write that fails means `FFmpeg` stopped reading; its exit status says why.
        if let Some(mut stdin) = stdin {
            let _ = stdin.write_all(&picture).await;
        }
    };
    let ((), output) = tokio::time::timeout(limit, async { tokio::join!(feed, child.wait_with_output()) })
        .await
        .map_err(|_| ApiError::new(StatusCode::GATEWAY_TIMEOUT, "timeout", "Drawing the scope took too long."))?;
    let output = output.map_err(|e| ApiError::internal(&e))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(ApiError::internal(&format!("ffmpeg could not draw the scope: {}", output.status)));
    }
    Ok(output.stdout)
}

#[utoipa::path(
    get,
    path = "/api/projects/{pid}/scopes",
    tag = "files",
    params(
        ("pid" = String, Path, description = "Project id"),
        ("version" = String, Query, description = "Timeline version"),
        ("t" = f64, Query, description = "Seconds on the timeline"),
        ("kind" = String, Query, description = "waveform, parade, vectorscope or histogram"),
    ),
    responses(
        (status = 200, description = "The scope", content_type = "image/png", body = Vec<u8>),
        (status = 400, description = "Bad time or version, or outside the timeline", body = ErrorBody),
        (status = 422, description = "No such kind of scope", body = ErrorBody),
        (status = 503, description = "Busy, or the engine is starting", body = ErrorBody),
        (status = 504, description = "Drawing took too long", body = ErrorBody),
    )
)]
async fn scopes(
    State(state): State<AppState>,
    Segments(project): Segments<String>,
    Query(query): Query<ScopesQuery>,
) -> ApiResult<impl IntoResponse> {
    let kind = query.kind.as_deref().and_then(Kind::parse).ok_or_else(|| {
        let message = "A scope is waveform, parade, vectorscope or histogram.";
        ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "unknown_kind", message)
    })?;
    let version = query.version.filter(|v| timeline_version(v));
    let at = query.t.and_then(|t| t.parse::<f64>().ok()).filter(|t| t.is_finite() && *t >= 0.0);
    let (true, Some(version), Some(at)) = (safe_segment(&project), version, at) else {
        return Err(ApiError::invalid("Give a timeline version and a time in seconds."));
    };
    let _turn = turn(&DRAWING).await?;
    let picture = still(&state, &project, &version, at).await?;
    let png = draw(&state.config.ffmpeg, kind.filter(), picture, FFMPEG_TIMEOUT).await?;
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, no-store")], png))
}

#[cfg(test)]
mod tests;
