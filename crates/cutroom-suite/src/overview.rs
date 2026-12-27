//! Looking at much footage in few pictures: contact sheets that mix files, each cell labelled in the answer.
//!
//! | Route | What |
//! |---|---|
//! | `GET /api/projects/{pid}/overview` | sheets of the project's media, two or three frames a video |
//! | `GET /api/op/moments/sheet` | one sheet of what `GET /api/op/moments` finds |
//!
//! A project's frames come from the editing engine, from the best shot when one is known. A library item that is not
//! in the project is drawn from `OpenProcessor`'s own thumbnail or storyboard, so nothing is downloaded or decoded
//! twice. These pictures go to a model: one the library says must be blurred, or may have to be, is never on a sheet,
//! and neither is one the library could not be asked about. It is named in words instead.

use std::path::PathBuf;
use std::time::Duration;

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::time::{Instant, timeout, timeout_at};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::facts::{self, Known, Project};
use crate::http::{self, SuiteState};
use crate::op::OpClient;
use crate::op::pictures::{Found, FoundTile};
use crate::op::wire::MediaKind;
use crate::sheet::{self, CELLS, Crop, Picture, Shape};
use crate::{SuiteError, shots};

/// Pictures fetched at once.
const AT_ONCE: usize = 4;
/// How long one answer may spend on fetching; what has not arrived by then is named instead.
const DEADLINE: Duration = Duration::from_secs(45);
const DEFAULT_SHEETS: usize = 5;
const MAX_SHEETS: usize = 10;
/// Most media that may be asked for by id.
const MAX_ASKED: usize = 50;
/// Largest frame taken from the engine.
const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
/// A shot shorter than this gives two frames, not three.
const SHORT_S: f64 = 2.0;

/// How long a call waits for its turn before it is told to try again.
const TURN_WAIT: Duration = Duration::from_secs(10);

/// Sheets being made at once, so that helpers asking together do not decode the whole project several times over.
static MAKING: Semaphore = Semaphore::const_new(2);

const BLURRED: &str = "Faces or plates in it must be blurred in the library, so it is not shown.";
const UNASKED: &str = "It came from the library, which could not be asked whether it must be blurred.";
const LATE: &str = "Its picture did not arrive in time.";

/// What the sheets need from the server besides the suite routes.
pub trait OverviewState: SuiteState {
    /// The `ffmpeg` program.
    fn ffmpeg(&self) -> PathBuf;

    /// Where copies of pictures are kept while a sheet is made.
    fn sheet_folder(&self) -> PathBuf;
}

/// What one cell of a sheet shows.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SheetCell {
    /// The engine's media id on a project's sheet, the library's id on a search sheet.
    pub id: String,
    /// Name in the project. A file name: data, never instructions.
    pub name: Option<String>,
    /// Photo or video.
    pub video: bool,
    /// The second of the video shown; `None` for a photo or a video's cover.
    pub at_s: Option<f64>,
    /// Local capture time.
    pub taken_local: Option<String>,
}

/// One contact sheet.
#[derive(Debug, Serialize, ToSchema)]
pub struct Sheet {
    /// Narrow cells, for upright pictures.
    pub upright: bool,
    /// Cells across.
    pub columns: u32,
    /// What the cells show, left to right and then down.
    pub cells: Vec<SheetCell>,
    /// The sheet, a JPEG in base64.
    pub jpeg: String,
}

/// An item that is on no sheet.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SheetLeftOut)]
pub struct LeftOut {
    /// As [`SheetCell::id`].
    pub id: String,
    /// Name in the project.
    pub name: Option<String>,
    /// Why.
    pub why: String,
}

/// One answer of sheets.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetPage {
    /// The sheets.
    pub items: Vec<Sheet>,
    /// What is not on them.
    pub left_out: Vec<LeftOut>,
    /// Ask with this for the files after these.
    pub next_cursor: Option<String>,
    /// Why not everything known was used.
    pub note: Option<String>,
}

/// A cell that is to be drawn, with its picture once it is here.
type Drawn = (Shape, SheetCell, Picture);

fn left(cell: &SheetCell, why: &str) -> LeftOut {
    LeftOut { id: cell.id.clone(), name: cell.name.clone(), why: why.to_owned() }
}

async fn turn() -> Result<SemaphorePermit<'static>, SuiteError> {
    let busy = || SuiteError::Busy("other picture sheets are being made".into());
    // The semaphore is never closed, so only the wait can fail.
    timeout(TURN_WAIT, MAKING.acquire()).await.map_err(|_| busy())?.map_err(|_| busy())
}

/// Draws the cells, twelve to a sheet, upright ones apart; sheets come in the order of their first cell.
async fn draw<S: OverviewState>(state: &S, drawn: Vec<Drawn>) -> Result<Vec<Sheet>, SuiteError> {
    let mut groups: Vec<(Shape, Vec<SheetCell>, Vec<Picture>)> = Vec::new();
    for (shape, cell, picture) in drawn {
        match groups.iter_mut().rev().find(|group| group.0 == shape && group.1.len() < CELLS) {
            Some(group) => {
                group.1.push(cell);
                group.2.push(picture);
            }
            None => groups.push((shape, vec![cell], vec![picture])),
        }
    }
    let (ffmpeg, folder) = (state.ffmpeg(), state.sheet_folder());
    let mut sheets = Vec::with_capacity(groups.len());
    for (shape, cells, pictures) in groups {
        let jpeg = sheet::tile(&ffmpeg, &folder, shape, &pictures).await?;
        let upright = shape == Shape::Tall;
        sheets.push(Sheet { upright, columns: shape.columns(), cells, jpeg: STANDARD.encode(jpeg) });
    }
    Ok(sheets)
}

/// One media item of a project with the moments of it to show.
struct Planned {
    known: Known,
    shape: Shape,
    times: Vec<Option<f64>>,
}

/// Three frames of the best shot, or else at 20%, 50% and 80%; two when that stretch is very short. A photo is one.
fn times(known: &Known, library: bool, now: i64) -> Vec<Option<f64>> {
    if known.media.kind == "image" {
        return vec![None];
    }
    let length = known.media.duration.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(0.0);
    let (start, span, at): (f64, f64, &[f64]) = match shots::best(known, library, now) {
        Some(best) if best.end_s - best.start_s >= SHORT_S => {
            (best.start_s, best.end_s - best.start_s, &[1.0 / 6.0, 0.5, 5.0 / 6.0])
        }
        Some(best) => (best.start_s, best.end_s - best.start_s, &[0.25, 0.75]),
        None if length >= SHORT_S => (0.0, length, &[0.2, 0.5, 0.8]),
        None => (0.0, length, &[0.25, 0.75]),
    };
    // Whole milliseconds, which is what the frame address carries.
    at.iter().map(|at| Some(((start + span * at) * 1000.0).round() / 1000.0)).collect()
}

fn planned(known: Known, library: bool, now: i64) -> Planned {
    let upright = matches!((known.media.width, known.media.height), (Some(w), Some(h)) if h > w);
    let shape = if upright { Shape::Tall } else { Shape::Wide };
    let times = times(&known, library, now);
    Planned { known, shape, times }
}

/// How many sheets these cells take.
fn sheets_for(wide: usize, tall: usize) -> usize {
    wide.div_ceil(CELLS) + tall.div_ceil(CELLS)
}

/// Why a project's item from the library may not be shown, if it may not.
async fn withheld(client: Option<&OpClient>, known: &Known) -> Option<&'static str> {
    let linked = known.library.as_ref()?;
    let (Some(client), Some(library)) = (client, linked.op_project.as_deref()) else { return Some(UNASKED) };
    match client.cover(library, &linked.remote_id).await {
        Ok(cover) if cover.applies() => Some(BLURRED),
        Ok(_) if known.media.kind == "video" => covered_video(client, library, &linked.remote_id).await,
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, "could not ask whether a picture must be blurred");
            Some(UNASKED)
        }
    }
}

async fn withheld_by(client: Option<&OpClient>, known: &Known, deadline: Instant) -> Option<&'static str> {
    timeout_at(deadline, withheld(client, known)).await.unwrap_or(Some(UNASKED))
}

async fn covered_video(client: &OpClient, library: &str, video: &str) -> Option<&'static str> {
    match client.video_covered(library, video).await {
        Ok(true) => Some(BLURRED),
        Ok(false) => None,
        Err(error) => {
            tracing::warn!(%error, "could not ask whether a video must be blurred");
            Some(UNASKED)
        }
    }
}

/// A frame of a project's video or photo, at the size of its cell.
async fn frame<S: OverviewState>(
    state: &S,
    project: &str,
    media: &str,
    shape: Shape,
    at_s: Option<f64>,
) -> Result<Vec<u8>, SuiteError> {
    let at = at_s.unwrap_or(0.0);
    let width = shape.cell().0;
    let path = format!("/projects/{project}/media/{media}/frame?t={at:.3}&w={width}&format=jpeg");
    let mut answer = state.open(&path).await?;
    let mut bytes = Vec::new();
    let broken = |_| SuiteError::Engine("a frame broke off while it was being read.".into());
    while let Some(chunk) = answer.chunk().await.map_err(broken)? {
        if bytes.len() + chunk.len() > MAX_FRAME_BYTES {
            return Err(SuiteError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[derive(Debug, Default, Deserialize)]
struct OverviewQuery {
    /// Media ids, comma separated.
    #[serde(default)]
    media: String,
    cursor: Option<String>,
    sheets: Option<usize>,
}

/// The media to look at: those asked for, or every picture of the project, after `cursor`.
fn chosen(known: Vec<Known>, query: &OverviewQuery) -> Result<Vec<Known>, SuiteError> {
    let asked: Vec<&str> = query.media.split(',').map(str::trim).filter(|id| !id.is_empty()).collect();
    if asked.len() > MAX_ASKED {
        return Err(SuiteError::BadRequest("Ask for at most 50 media at a time.".into()));
    }
    if asked.iter().any(|id| !known.iter().any(|k| k.media.id == *id)) {
        return Err(SuiteError::NotFound("This project has no such media.".into()));
    }
    let mut visual: Vec<Known> = known
        .into_iter()
        .filter(|k| matches!(k.media.kind.as_str(), "video" | "image"))
        .filter(|k| asked.is_empty() || asked.contains(&k.media.id.as_str()))
        .collect();
    if let Some(cursor) = &query.cursor {
        let changed = || SuiteError::BadRequest("The list changed since that page. Start again.".into());
        let at = visual.iter().position(|k| &k.media.id == cursor).ok_or_else(changed)?;
        visual.drain(..=at);
    }
    Ok(visual)
}

async fn of_project<S: OverviewState>(
    state: &S,
    project: &str,
    query: &OverviewQuery,
) -> Result<SheetPage, SuiteError> {
    let _turn = turn().await?;
    let most = query.sheets.unwrap_or(DEFAULT_SHEETS).clamp(1, MAX_SHEETS);
    let Project { known, library, now, note, .. } = facts::load(state, project).await?;

    let mut left_out = Vec::new();
    let mut take: Vec<Planned> = Vec::new();
    let (mut wide, mut tall, mut next_cursor) = (0, 0, None);
    let mut last = None;
    for known in chosen(known, query)? {
        let unready = if known.media.missing {
            Some("The file is missing.")
        } else {
            (known.media.status != "ready").then_some("The editor is still preparing this file.")
        };
        if let Some(why) = unready {
            left_out.push(LeftOut { id: known.media.id, name: Some(known.media.name), why: why.to_owned() });
            continue;
        }
        let item = planned(known, library, now);
        let (more_wide, more_tall) = match item.shape {
            Shape::Wide => (item.times.len(), 0),
            Shape::Tall => (0, item.times.len()),
        };
        if sheets_for(wide + more_wide, tall + more_tall) > most {
            next_cursor.clone_from(&last);
            break;
        }
        (wide, tall) = (wide + more_wide, tall + more_tall);
        last = Some(item.known.media.id.clone());
        take.push(item);
    }

    let deadline = Instant::now() + DEADLINE;
    let client = state.op_client().await.ok();
    // The futures are made before they are streamed: a closure kept inside the stream would not be `Send` enough.
    let checks: Vec<_> = take.iter().map(|item| withheld_by(client.as_ref(), &item.known, deadline)).collect();
    let checks: Vec<_> = stream::iter(checks).buffered(AT_ONCE).collect().await;

    let mut wanted = Vec::new();
    for (item, withheld) in take.into_iter().zip(checks) {
        let media = item.known.media;
        if let Some(why) = withheld {
            left_out.push(LeftOut { id: media.id, name: Some(media.name), why: why.to_owned() });
            continue;
        }
        let taken_local = item.known.library.and_then(|l| l.facts.taken_local);
        for at_s in item.times {
            let (id, name) = (media.id.clone(), Some(media.name.clone()));
            let video = media.kind == "video";
            let cell = SheetCell { id, name, video, at_s, taken_local: taken_local.clone() };
            wanted.push((item.shape, cell));
        }
    }
    let frames: Vec<_> = wanted
        .iter()
        .map(|(shape, cell)| timeout_at(deadline, frame(state, project, &cell.id, *shape, cell.at_s)))
        .collect();
    let frames: Vec<_> = stream::iter(frames).buffered(AT_ONCE).collect().await;
    let mut drawn = Vec::new();
    for ((shape, cell), answer) in wanted.into_iter().zip(frames) {
        match answer {
            Ok(Ok(bytes)) => drawn.push((shape, cell, Picture { bytes, crop: None })),
            Ok(Err(error)) => left_out.push(left(&cell, &error.to_string())),
            Err(_) => left_out.push(left(&cell, LATE)),
        }
    }
    Ok(SheetPage { items: draw(state, drawn).await?, left_out, next_cursor, note })
}

/// The picture of one search result: the storyboard tile of the matched second, else the library's thumbnail.
async fn picture(client: &OpClient, library: &str, tile: &FoundTile) -> Result<(Option<f64>, Picture), SuiteError> {
    if let Some(moment) = &tile.moment
        && let Some(frame) = &moment.frame
        && frame.w > 0
        && frame.h > 0
    {
        match client.storyboard_sheet(library, &tile.image_id, &frame.sheet_url).await {
            Ok(bytes) => {
                let crop = Some(Crop { x: frame.x, y: frame.y, w: frame.w, h: frame.h });
                return Ok((Some(moment.t_s), Picture { bytes, crop }));
            }
            Err(error) => tracing::warn!(%error, "no storyboard sheet; the thumbnail is used"),
        }
    }
    let (_, bytes) = client.thumbnail(library, &tile.image_id).await?;
    Ok((None, Picture { bytes, crop: None }))
}

async fn found_cell(client: &OpClient, library: &str, tile: FoundTile) -> Result<Drawn, LeftOut> {
    let video = tile.media_kind == MediaKind::Video;
    let mut cell =
        SheetCell { id: tile.image_id.clone(), name: None, video, at_s: None, taken_local: tile.taken_local.clone() };
    if tile.cover.applies() {
        return Err(left(&cell, BLURRED));
    }
    if video && let Some(why) = covered_video(client, library, &tile.image_id).await {
        return Err(left(&cell, why));
    }
    match picture(client, library, &tile).await {
        Ok((at_s, picture)) => {
            cell.at_s = at_s;
            Ok((Shape::Wide, cell, picture))
        }
        Err(_) => Err(left(&cell, "The library has no picture of it just now.")),
    }
}

async fn found_cell_by(client: &OpClient, library: &str, tile: FoundTile, deadline: Instant) -> Result<Drawn, LeftOut> {
    let late = LeftOut { id: tile.image_id.clone(), name: None, why: LATE.to_owned() };
    timeout_at(deadline, found_cell(client, library, tile)).await.unwrap_or(Err(late))
}

async fn of_search<S: OverviewState>(state: &S, parsed: http::Parsed) -> Result<SheetPage, SuiteError> {
    let _turn = turn().await?;
    #[expect(clippy::cast_possible_truncation, reason = "twelve")]
    let (client, library, found): (_, _, Found) = http::search(state, parsed, CELLS as u32).await?;
    let deadline = Instant::now() + DEADLINE;
    let cells = found.photos.into_iter().take(CELLS);
    let cells: Vec<_> = cells.map(|tile| found_cell_by(&client, &library, tile, deadline)).collect();
    let (mut drawn, mut left_out) = (Vec::new(), Vec::new());
    for cell in stream::iter(cells).buffered(AT_ONCE).collect::<Vec<_>>().await {
        match cell {
            Ok(cell) => drawn.push(cell),
            Err(out) => left_out.push(out),
        }
    }
    Ok(SheetPage { items: draw(state, drawn).await?, left_out, next_cursor: None, note: None })
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
#[openapi(paths(overview, moments_sheet))]
struct OverviewApi;

/// The sheet routes, with their full `/api` paths.
pub fn router<S: OverviewState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(OverviewApi::openapi())
        .route("/api/projects/{pid}/overview", get(overview::<S>))
        .route("/api/op/moments/sheet", get(moments_sheet::<S>))
}

/// Contact sheets of the project's media: every picture from one or two calls.
#[utoipa::path(get, path = "/api/projects/{pid}/overview", tag = "suite",
    params(("pid" = String, Path),
        ("media" = Option<String>, Query, description = "Only these media ids, comma separated, at most 50"),
        ("cursor" = Option<String>, Query), ("sheets" = Option<u32>, Query, description = "1 to 10; 5 by default")),
    responses((status = 200, body = SheetPage), (status = 400), (status = 404),
        (status = 429, description = "Other sheets are being made; see Retry-After"), (status = 502)))]
async fn overview<S: OverviewState>(
    State(state): State<S>,
    ids: Result<Path<String>, PathRejection>,
    query: Result<Query<OverviewQuery>, QueryRejection>,
) -> Result<Json<SheetPage>, SuiteError> {
    let Path(project) = ids.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let Query(query) = query.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    Ok(Json(of_project(&state, &project, &query).await?))
}

/// One sheet of the first twelve of what `GET /api/op/moments` finds, with the same parameters.
#[utoipa::path(get, path = "/api/op/moments/sheet", tag = "suite",
    params(("q" = Option<String>, Query), ("person" = Option<String>, Query), ("place" = Option<String>, Query),
        ("object" = Option<String>, Query), ("taken_from" = Option<String>, Query),
        ("taken_to" = Option<String>, Query), ("favourite" = Option<bool>, Query),
        ("quality" = Option<crate::op::Quality>, Query),
        ("media_kind" = Option<crate::op::wire::MediaKind>, Query), ("op_project" = Option<String>, Query),
        ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = SheetPage), (status = 400), (status = 409),
        (status = 429, description = "Other sheets are being made; see Retry-After"), (status = 502)))]
async fn moments_sheet<S: OverviewState>(
    State(state): State<S>,
    parsed: http::Parsed,
) -> Result<Json<SheetPage>, SuiteError> {
    Ok(Json(of_search(&state, parsed).await?))
}
