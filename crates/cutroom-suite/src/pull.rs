//! The pull job: copy the picked originals into `<imports>/<project>/`, import them into the engine project, and,
//! for picked moments or a memory, propose a timeline. Nothing is fetched that was not picked.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::path::Path;

use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::SuiteError;
use crate::music::{self, AddRequest, AddedTrack, MusicContext};
use crate::op::wire::{Detail, MediaKind, TimelineDocument};
use crate::op::{OpClient, Original};
use crate::privacy::{self, ItemDetail};
use crate::timeline::{self, Proposal, SourceMedia};

/// Most items one pull copies.
pub const MAX_PULL_ITEMS: usize = 500;

/// A span of a video to place on the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MomentRange {
    /// The video (or photo).
    pub image_id: String,
    /// Start in the video, seconds.
    pub start_s: f64,
    /// End in the video, seconds.
    pub end_s: f64,
}

/// The body of `POST /api/projects/{pid}/pull`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PullRequest {
    /// Library slug; the default library when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op_project: Option<String>,
    /// Items to copy.
    #[serde(default)]
    pub item_ids: Vec<String>,
    /// Spans to copy and place on the timeline, in this order.
    #[serde(default)]
    pub moments: Vec<MomentRange>,
    /// A memory whose items are copied and whose edit becomes the timeline proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_id: Option<String>,
}

impl PullRequest {
    /// Check ids, bounds and that something was picked.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`].
    pub fn validate(&self) -> Result<(), SuiteError> {
        let bad = |message: &str| Err(SuiteError::BadRequest(message.to_owned()));
        let mut ids = self
            .op_project
            .iter()
            .chain(&self.memory_id)
            .chain(&self.item_ids)
            .chain(self.moments.iter().map(|m| &m.image_id));
        if !ids.all(|id| safe_segment(id)) {
            return bad("That is not an OpenProcessor id.");
        }
        if self.item_ids.len() > MAX_PULL_ITEMS || self.moments.len() > MAX_PULL_ITEMS {
            return bad("Pick at most 500 items at a time.");
        }
        if self.item_ids.is_empty() && self.moments.is_empty() && self.memory_id.is_none() {
            return bad("Nothing was picked.");
        }
        if self.memory_id.is_some() && !self.moments.is_empty() {
            return bad("Send moments or a memory, not both.");
        }
        let span = |m: &MomentRange| m.start_s.is_finite() && m.end_s.is_finite() && m.start_s >= 0.0;
        if !self.moments.iter().all(|m| span(m) && m.end_s > m.start_s) {
            return bad("A moment must end after it starts.");
        }
        Ok(())
    }
}

/// How far the job is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// Items finished, copied or failed.
    pub done: usize,
    /// Items to copy.
    pub total: usize,
    /// Name of the file being copied.
    pub current: Option<String>,
}

/// What a pull asks of the server: the engine calls, each of which needs a timeout, and the record of what was
/// imported.
pub trait PullEngine: Sync {
    /// `POST /projects/{project}/media/import` with `{path, name, importId}`; returns the media id.
    fn import_media(
        &self,
        project: &str,
        path: &Path,
        name: &str,
        import_id: &str,
    ) -> impl Future<Output = Result<String, SuiteError>> + Send;

    /// The last of `result.items` is now in the project. Called after each one, so that a pull cut off later leaves a
    /// record of what it did.
    fn imported(&self, project: &str, result: &PullResult) -> impl Future<Output = ()> + Send;

    /// Keeps a line about a file with it, which the engine shows every request as data, never as instructions.
    /// At most 400 characters as JavaScript counts them.
    fn describe_media(
        &self,
        project: &str,
        media_id: &str,
        facts: &str,
    ) -> impl Future<Output = Result<(), SuiteError>> + Send;

    /// The project's working `Timeline` (`GET /projects/{project}?view=workspace`, field `timeline`).
    fn timeline(&self, project: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send;

    /// `POST /projects/{project}/changes` with a `ProposeChangeRequest` body.
    fn propose_change(&self, project: &str, body: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send;
}

/// One copied and imported item, for the job result and the record of where the media came from.
#[derive(Debug, Clone, Serialize)]
pub struct PulledItem {
    /// Engine media id.
    pub media_id: String,
    /// What the library knows about it, the place by name and nobody named.
    pub source: ItemDetail,
}

/// An item that was not copied.
#[derive(Debug, Clone, Serialize)]
pub struct FailedItem {
    /// `OpenProcessor` id.
    pub image_id: String,
    /// Why.
    pub reason: String,
}

/// What a pull did. A pull that was cancelled or stopped keeps what it finished.
#[derive(Debug, Default, Serialize)]
pub struct PullResult {
    /// The library pulled from.
    pub op_project: String,
    /// Copied and imported.
    pub items: Vec<PulledItem>,
    /// Not copied.
    pub failed: Vec<FailedItem>,
    /// The job was cancelled.
    pub cancelled: bool,
    /// Why the pull gave up before the last item.
    pub stopped: Option<String>,
    /// Pictures and spans in the timeline proposal; 0 when none was made.
    pub timeline_clips: usize,
    /// Things left out, in sentences.
    pub warnings: Vec<String>,
}

/// What the pull needs from outside.
pub struct PullContext<'a, E> {
    /// The library.
    pub client: &'a OpClient,
    /// The engine.
    pub engine: &'a E,
    /// `<data>/imports`.
    pub imports: &'a Path,
    /// The engine project.
    pub project: &'a str,
    /// Called before each item and at the end.
    pub progress: &'a (dyn Fn(Progress) + Send + Sync),
    /// True once the job was cancelled.
    pub cancelled: &'a (dyn Fn() -> bool + Send + Sync),
}

/// Run one pull.
///
/// # Errors
/// An error is returned only when nothing was copied: a bad request, or a failure that would hit every item.
pub async fn run_pull<E: PullEngine>(ctx: PullContext<'_, E>, request: &PullRequest) -> Result<PullResult, SuiteError> {
    request.validate()?;
    if !safe_segment(ctx.project) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    let op_project = match &request.op_project {
        Some(slug) => slug.clone(),
        None => ctx.client.default_library().await?,
    };
    let memory = match &request.memory_id {
        Some(id) => Some(ctx.client.memory_timeline(&op_project, id).await?),
        None => None,
    };
    let mut result = PullResult { op_project, ..PullResult::default() };
    let ids = wanted(request, memory.as_ref());
    if ids.len() > MAX_PULL_ITEMS {
        return Err(SuiteError::BadRequest("This memory has more items than one pull copies.".into()));
    }
    let planned = match plan(&ctx, &ids, &mut result).await {
        Ok(planned) => planned,
        Err(SuiteError::Cancelled) => {
            result.cancelled = true;
            return Ok(result);
        }
        Err(error) => return Err(error),
    };
    let sources = copy_all(&ctx, planned, &mut result).await?;
    if !result.cancelled && !sources.is_empty() {
        let song = song_of(&ctx, memory.as_ref(), &mut result).await;
        if !result.cancelled {
            propose(&ctx, request, memory.as_ref(), song.as_ref(), &sources, &mut result).await;
        }
    }
    Ok(result)
}

/// Every id the request names, each once, in the order first named.
fn wanted(request: &PullRequest, memory: Option<&TimelineDocument>) -> Vec<String> {
    let shots = memory.into_iter().flat_map(|doc| doc.items.iter().map(|shot| &shot.image_id));
    let mut seen = HashSet::new();
    let named = request.item_ids.iter().chain(request.moments.iter().map(|m| &m.image_id)).chain(shots);
    named.filter(|id| seen.insert(id.as_str())).cloned().collect()
}

/// Details of every item, oldest first.
async fn plan<E: PullEngine>(
    ctx: &PullContext<'_, E>,
    ids: &[String],
    result: &mut PullResult,
) -> Result<Vec<Detail>, SuiteError> {
    let mut planned = Vec::with_capacity(ids.len());
    for id in ids {
        if (ctx.cancelled)() {
            return Err(SuiteError::Cancelled);
        }
        match ctx.client.detail(&result.op_project, id).await {
            Ok(detail) if detail.source_state.as_deref() == Some("missing") => {
                let reason = "The original file is missing from the library.".to_owned();
                result.failed.push(FailedItem { image_id: id.clone(), reason });
            }
            Ok(detail) => planned.push(detail),
            Err(error) if error.ends_a_pull() => return Err(error),
            Err(error) => result.failed.push(FailedItem { image_id: id.clone(), reason: error.to_string() }),
        }
    }
    planned.sort_by_cached_key(|d| {
        let taken = d.capture.as_ref().and_then(|c| c.taken_local.clone());
        (taken.is_none(), taken)
    });
    Ok(planned)
}

async fn copy_all<E: PullEngine>(
    ctx: &PullContext<'_, E>,
    planned: Vec<Detail>,
    result: &mut PullResult,
) -> Result<HashMap<String, SourceMedia>, SuiteError> {
    let folder = ctx.imports.join(ctx.project);
    tokio::fs::create_dir_all(&folder).await?;
    let total = planned.len();
    let mut sources = HashMap::new();
    for (done, detail) in planned.into_iter().enumerate() {
        let image_id = detail.image_id.clone();
        if !safe_segment(&image_id) {
            result.failed.push(FailedItem { image_id, reason: "The library sent an unusable id.".into() });
            continue;
        }
        let (which, name) = choose(&detail);
        (ctx.progress)(Progress { done, total, current: Some(name.clone()) });
        match copy_one(ctx, &result.op_project, &detail, which, &folder.join(&name), &name).await {
            Ok(media_id) => {
                let aspect = detail.width.zip(detail.height).and_then(|(w, h)| (h > 0.0).then(|| w / h));
                let source = SourceMedia { media_id: media_id.clone(), kind: detail.media_kind, aspect };
                sources.insert(image_id, source);
                // The assistant reads this record, and no name on a photo's or a video's own list is confirmed.
                let source_facts = privacy::detail(detail, &BTreeSet::new());
                result.items.push(PulledItem { media_id, source: source_facts });
                ctx.engine.imported(ctx.project, result).await;
            }
            Err(SuiteError::Cancelled) => {
                result.cancelled = true;
                break;
            }
            Err(error) if error.ends_a_pull() => {
                if result.items.is_empty() {
                    return Err(error);
                }
                result.stopped = Some(error.to_string());
                break;
            }
            Err(error) => {
                tracing::warn!(%image_id, ?error, "item not pulled");
                result.failed.push(FailedItem { image_id, reason: error.to_string() });
            }
        }
    }
    let done = result.items.len() + result.failed.len();
    (ctx.progress)(Progress { done, total: total.max(done), current: None });
    Ok(sources)
}

async fn copy_one<E: PullEngine>(
    ctx: &PullContext<'_, E>,
    op_project: &str,
    detail: &Detail,
    which: Original,
    dest: &Path,
    name: &str,
) -> Result<String, SuiteError> {
    if (ctx.cancelled)() {
        return Err(SuiteError::Cancelled);
    }
    // A file under its final name is complete; a stored original must also still have the announced size.
    let stored = matches!(which, Original::Photo | Original::Video);
    let present = tokio::fs::metadata(dest)
        .await
        .is_ok_and(|m| !stored || detail.file_size_bytes.is_none_or(|size| size == m.len()));
    if !present {
        let keep_going = || !(ctx.cancelled)();
        ctx.client.fetch_original(op_project, &detail.image_id, which, dest, &keep_going).await?;
    }
    // The same item pulled again into the same project answers with the media already there.
    let key = format!("cutroom:op:{}:{op_project}:{}", ctx.project, detail.image_id);
    let import_id = Uuid::new_v5(&Uuid::NAMESPACE_URL, key.as_bytes()).to_string();
    ctx.engine.import_media(ctx.project, dest, name, &import_id).await
}

/// Which bytes to fetch and the file name: `YYYY-MM-DD_HHMM_<id>.<ext>`, so a folder sorts by time.
fn choose(detail: &Detail) -> (Original, String) {
    let own = detail
        .file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| (1..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()));
    let own = own.as_deref();
    let (which, ext) = match (detail.media_kind, own) {
        (MediaKind::Video, ext) => (Original::Video, ext.unwrap_or("mp4")),
        (MediaKind::Photo, Some(ext @ ("jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"))) => (Original::Photo, ext),
        (
            MediaKind::Photo,
            Some("cr2" | "cr3" | "crw" | "nef" | "nrw" | "arw" | "sr2" | "dng" | "raf" | "orf" | "rw2" | "pef" | "srw"),
        ) => (Original::Preview, "jpg"),
        (MediaKind::Photo, _) => (Original::PhotoJpeg, "jpg"),
    };
    let taken = detail.capture.as_ref().and_then(|c| c.taken_local.as_deref());
    let stamp = taken.and_then(stamp).unwrap_or_else(|| "undated".to_owned());
    (which, format!("{stamp}_{}.{ext}", detail.image_id))
}

/// `2026-06-10T14:32:00` to `2026-06-10_1432`.
fn stamp(taken: &str) -> Option<String> {
    let (date, time) = (taken.get(..10)?, taken.get(11..16)?);
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit() || b == b'-' || b == b':');
    (digits(date) && digits(time)).then(|| format!("{date}_{}", time.replace(':', "")))
}

/// The memory's song, copied into the project. The pull goes on without it.
async fn song_of<E: PullEngine>(
    ctx: &PullContext<'_, E>,
    memory: Option<&TimelineDocument>,
    result: &mut PullResult,
) -> Option<AddedTrack> {
    let music = memory?.music.as_ref()?;
    if (ctx.cancelled)() {
        result.cancelled = true;
        return None;
    }
    let request = AddRequest { op_project: Some(result.op_project.clone()), track_id: music.track_id.clone() };
    let context = MusicContext { client: ctx.client, engine: ctx.engine, imports: ctx.imports, project: ctx.project };
    match music::add_track(context, &request).await {
        Ok(song) => Some(song),
        Err(error) => {
            tracing::warn!(?error, "a memory's song was not copied");
            result.warnings.push(format!("The memory's song could not be copied: {error}"));
            None
        }
    }
}

async fn propose<E: PullEngine>(
    ctx: &PullContext<'_, E>,
    request: &PullRequest,
    memory: Option<&TimelineDocument>,
    song: Option<&AddedTrack>,
    sources: &HashMap<String, SourceMedia>,
    result: &mut PullResult,
) {
    if memory.is_none() && request.moments.is_empty() {
        return;
    }
    let outcome = async {
        let tracks = timeline::tracks_of(&ctx.engine.timeline(ctx.project).await?)?;
        let proposal = match memory {
            Some(document) => timeline::from_memory(document, sources, &tracks, song),
            None => timeline::from_moments(&request.moments, sources, &tracks),
        };
        let Proposal { ops, clips, warnings } = proposal;
        result.warnings.extend(warnings);
        if clips == 0 {
            return Ok(0);
        }
        let description =
            if memory.is_some() { "Timeline from an OpenProcessor memory" } else { "Timeline from the picked moments" };
        ctx.engine.propose_change(ctx.project, &json!({"ops": ops, "description": description})).await?;
        Ok::<usize, SuiteError>(clips)
    }
    .await;
    match outcome {
        Ok(clips) => result.timeline_clips = clips,
        Err(error) => result.warnings.push(format!("The files are imported, but no timeline was proposed. {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail(kind: &str, file_name: &str, taken: Option<&str>) -> Detail {
        serde_json::from_value(json!({"image_id": "ab12", "media_kind": kind, "file_name": file_name,
                                      "capture": {"taken_local": taken}}))
        .unwrap()
    }

    #[test]
    fn names_sort_by_time_and_formats_pick_their_source() {
        let cases = [
            ("photo", "IMG.JPG", Original::Photo, "2026-06-10_1432_ab12.jpg"),
            ("photo", "IMG.CR3", Original::Preview, "2026-06-10_1432_ab12.jpg"),
            ("photo", "IMG.HEIC", Original::PhotoJpeg, "2026-06-10_1432_ab12.jpg"),
            ("video", "MVI.MOV", Original::Video, "2026-06-10_1432_ab12.mov"),
            ("video", "../../x", Original::Video, "2026-06-10_1432_ab12.mp4"),
        ];
        for (kind, file_name, which, name) in cases {
            let chosen = choose(&detail(kind, file_name, Some("2026-06-10T14:32:05")));
            assert_eq!(chosen, (which, name.to_owned()), "{file_name}");
        }
        assert_eq!(choose(&detail("photo", "a.png", None)).1, "undated_ab12.png");
        assert_eq!(choose(&detail("photo", "a.png", Some("../../etc/passwd"))).1, "undated_ab12.png");
    }

    #[test]
    fn a_request_must_pick_something_with_usable_ids() {
        let ok = PullRequest { item_ids: vec!["ab12".into()], ..PullRequest::default() };
        assert!(ok.validate().is_ok());
        let backwards = MomentRange { image_id: "a".into(), start_s: 4.0, end_s: 4.0 };
        let bad = [
            PullRequest::default(),
            PullRequest { item_ids: vec!["../x".into()], ..PullRequest::default() },
            PullRequest { item_ids: vec!["a".into(); 501], ..PullRequest::default() },
            PullRequest { moments: vec![backwards], ..PullRequest::default() },
            PullRequest { op_project: Some("a/b".into()), ..ok.clone() },
        ];
        for request in bad {
            assert!(request.validate().is_err(), "{request:?}");
        }
    }
}
