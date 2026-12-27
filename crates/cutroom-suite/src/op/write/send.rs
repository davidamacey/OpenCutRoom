//! Footage of a project sent to the library. A file the library can read already is named by its path there; any other
//! is copied into the shared films folder under a name made of its bytes, so the same file is one item however often it
//! is sent. Photos go in as a batch, videos through a bulk ingest and its scan; then each media item is linked to its
//! library id and the analysis of a new video is asked for.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use cutroom_core::id::safe_segment;
use cutroom_core::paths::{resolved, resolved_all};
use cutroom_core::store::suite_links::SuiteLink;
use cutroom_core::{FailedPolls, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use super::WriteClient;
use crate::SuiteError;
use crate::facts::LIBRARY_SERVICE;
use crate::measure::{EngineReads, Scratch, cancellable};
use crate::memory_job::TEXT_CHARS;
use crate::net::{has_room, remote_text};
use crate::op::OpClient;

/// Most media items of one send.
pub const MAX_SEND_ITEMS: usize = 200;
/// The folder of copies inside the films folder.
const SENT_DIR: &str = "sent";
/// Photos in one batch.
const PHOTO_BATCH: usize = 16;
/// A file the library saw change this recently is left for its next pass, so a copy is dated at least this old.
const SETTLED: Duration = Duration::from_secs(60);
/// What an unfinished send says.
const STAYS: &str = "The send did not finish. What is marked as sent was handed to the library and stays there; \
    the library may also read copies already made in the films folder.";
/// What a video the library has not listed says.
const NOT_LISTED: &str = "The library has not listed it yet. It may still be reading it, hold the same file under \
    another name, or not have the films folder as a source.";

/// The body of `POST /api/projects/{pid}/library/send`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SendRequest {
    /// The library to send to.
    pub op_project: String,
    /// The project's media to send, at most 200.
    pub media_ids: Vec<String>,
}

impl SendRequest {
    /// The request with each media item once, in order.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`].
    pub fn checked(mut self) -> Result<Self, SuiteError> {
        let bad = |message: &str| Err(SuiteError::BadRequest(message.to_owned()));
        let mut seen = HashSet::new();
        self.media_ids.retain(|id| seen.insert(id.clone()));
        if !safe_segment(&self.op_project) {
            return bad("That is not an OpenProcessor id.");
        }
        if !self.media_ids.iter().all(|id| safe_segment(id)) {
            return bad("That is not a media id.");
        }
        if self.media_ids.is_empty() || self.media_ids.len() > MAX_SEND_ITEMS {
            return bad("Pick 1 to 200 files to send.");
        }
        Ok(self)
    }
}

/// Where one item stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SendState {
    /// Sent or about to be; the library has not listed or analysed it yet.
    #[default]
    Waiting,
    /// In the library.
    InLibrary,
    /// In the library and analysed.
    Analysed,
    /// Not sent.
    Refused,
    /// The library could not take or analyse it.
    Failed,
}

/// One media item of the request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SendItem {
    /// The project's media id.
    pub media_id: String,
    /// Where it stands.
    pub state: SendState,
    /// This job sent it, or its path, to the library.
    pub sent: bool,
    /// Its id in the library.
    pub image_id: Option<String>,
    /// Why it stands there.
    pub note: Option<String>,
}

/// What a send did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SendReport {
    /// The library.
    pub op_project: String,
    /// The items, in the order asked for.
    pub items: Vec<SendItem>,
    /// What to know about an unfinished send.
    pub note: Option<String>,
}

/// The folders a send reads from and writes to.
#[derive(Debug, Clone)]
pub struct Folders {
    /// The films folder, which the library reads too.
    pub films: PathBuf,
    /// The same folder as the library sees it.
    pub films_in_library: String,
    /// What else may be sent from: the media folders, the imports and the generated takes.
    pub readable: Vec<PathBuf>,
    /// The editing engine's data folder; a project's own copies are in `projects/<id>/media`.
    pub engine_data: PathBuf,
}

/// How long a send waits for the library.
#[derive(Debug, Clone, Copy)]
pub struct Waits {
    /// Between two looks.
    pub poll: Duration,
    /// For videos to be listed after the ingest run.
    pub register: Duration,
    /// For another ingest run of the library to end.
    pub busy: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        Self { poll: Duration::from_secs(3), register: minutes(10), busy: minutes(30) }
    }
}

/// What a send needs from outside.
pub struct SendContext<'a, E> {
    /// The library, with the read key.
    pub reader: &'a OpClient,
    /// The library, with the write key.
    pub writer: &'a WriteClient,
    /// The editing engine.
    pub engine: &'a E,
    /// Where the links are kept.
    pub store: &'a Store,
    /// Where files are read and put.
    pub folders: &'a Folders,
    /// The engine project.
    pub project: &'a str,
    /// The job's id, which the writes are keyed by.
    pub job: &'a str,
    /// How long to wait.
    pub waits: Waits,
    /// The job was cancelled.
    pub cancel: &'a CancellationToken,
    /// Told how far the send is and what has been sent.
    pub report: &'a (dyn Fn(f64, &SendReport) + Send + Sync),
}

/// Sends the media of one request and waits until the library has listed them.
///
/// # Errors
/// What the engine, the disk or the library fails with, and [`SuiteError::Cancelled`]; what was sent stays sent.
pub async fn send_footage<E: EngineReads>(
    ctx: SendContext<'_, E>,
    request: &SendRequest,
) -> Result<SendReport, SuiteError> {
    let items = request.media_ids.iter().map(|id| SendItem { media_id: id.clone(), ..SendItem::default() }).collect();
    let report = SendReport { op_project: request.op_project.clone(), items, note: Some(STAYS.to_owned()) };
    let mut send = Sending { ctx, report };
    let (videos, photos) = send.place_all().await?;
    send.ingest_videos(&videos).await?;
    send.ingest_photos(&photos).await?;
    send.look_up(&videos).await?;
    send.analyse().await?;
    send.report.note = None;
    send.tell(1.0);
    Ok(send.report)
}

/// One media item as the engine lists it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct EngineFile {
    id: String,
    kind: String,
    path: String,
    /// `linked`: `path` is absolute. Otherwise it is relative to the project's media folder.
    storage: Option<String>,
    missing: bool,
}

/// An item of the request and where the library reads its file.
type Placed = Vec<(usize, String)>;

/// Why a file has no place in the library.
enum NoPlace {
    Refused(&'static str),
    Failed(SuiteError),
}

impl<E: Into<SuiteError>> From<E> for NoPlace {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

struct Sending<'a, E> {
    ctx: SendContext<'a, E>,
    report: SendReport,
}

impl<E: EngineReads> Sending<'_, E> {
    fn tell(&self, fraction: f64) {
        (self.ctx.report)(fraction, &self.report);
    }

    fn mark(&mut self, index: usize, state: SendState, note: Option<&str>) {
        let item = &mut self.report.items[index];
        item.state = state;
        item.note = note.map(str::to_owned);
    }

    fn mark_sent(&mut self, placed: &[(usize, String)]) {
        for (index, _) in placed {
            self.report.items[*index].sent = true;
        }
    }

    async fn pause(&self) -> Result<(), SuiteError> {
        cancellable(self.ctx.cancel, async {
            tokio::time::sleep(self.ctx.waits.poll).await;
            Ok(())
        })
        .await
    }

    /// The media of the project the request names.
    async fn media(&self) -> Result<HashMap<String, EngineFile>, SuiteError> {
        if !safe_segment(self.ctx.project) {
            return Err(SuiteError::BadRequest("That is not a project id.".into()));
        }
        let path = format!("/projects/{}/media", self.ctx.project);
        let mut answer = cancellable(self.ctx.cancel, self.ctx.engine.read(&path)).await?;
        let media: Vec<EngineFile> = serde_json::from_value(answer["media"].take())
            .map_err(|_| SuiteError::Engine("its media list could not be read.".into()))?;
        Ok(media.into_iter().map(|file| (file.id.clone(), file)).collect())
    }

    /// The library ids of the items it already holds: what was pulled from this library, or sent to it before.
    async fn linked(&self) -> Result<HashMap<String, String>, SuiteError> {
        let ids: Vec<String> = self.report.items.iter().map(|item| item.media_id.clone()).collect();
        let found = self.ctx.store.library_facts(self.ctx.project.to_owned(), LIBRARY_SERVICE.to_owned(), &ids).await;
        let here = self.report.op_project.as_str();
        Ok(found
            .map_err(|e| SuiteError::Internal(e.to_string()))?
            .into_iter()
            .filter(|link| link.op_project.as_deref().is_none_or(|library| library == here))
            .map(|link| (link.media_id, link.remote_id))
            .collect())
    }

    /// Finds or makes, for each item the library does not hold, a file it can read: the videos and the photos.
    async fn place_all(&mut self) -> Result<(Placed, Placed), SuiteError> {
        let media = self.media().await?;
        let linked = self.linked().await?;
        let (mut videos, mut photos) = (Vec::new(), Vec::new());
        let total = self.report.items.len();
        for index in 0..total {
            let id = self.report.items[index].media_id.clone();
            let file = media.get(&id);
            if let Some(image) = linked.get(&id) {
                self.report.items[index].image_id = Some(image.clone());
                // A video's analysis is read at the end; anything else that is linked is simply there.
                if file.is_none_or(|file| file.kind != "video") {
                    self.mark(index, SendState::InLibrary, None);
                }
                continue;
            }
            let Some(file) = file else {
                self.mark(index, SendState::Refused, Some("It is not in this project."));
                continue;
            };
            let list = match file.kind.as_str() {
                _ if file.missing => Err("The file is gone."),
                "video" => Ok(&mut videos),
                "image" => Ok(&mut photos),
                _ => Err("Only videos and photos go to the library."),
            };
            match list {
                Err(why) => self.mark(index, SendState::Refused, Some(why)),
                Ok(list) => match self.place(file).await {
                    Ok(at) => list.push((index, at)),
                    Err(NoPlace::Refused(why)) => self.mark(index, SendState::Refused, Some(why)),
                    Err(NoPlace::Failed(error)) => return Err(error),
                },
            }
            #[expect(clippy::cast_precision_loss, reason = "at most 200 items")]
            self.tell(0.4 * (index + 1) as f64 / total as f64);
        }
        Ok((videos, photos))
    }

    /// Where the library reads this file, after checking that it may be sent at all.
    async fn place(&self, file: &EngineFile) -> Result<String, NoPlace> {
        let folders = self.ctx.folders;
        let own = folders.engine_data.join("projects").join(self.ctx.project).join("media");
        let (full, allowed) = if file.storage.as_deref() == Some("linked") {
            let full = PathBuf::from(&file.path);
            if !full.is_absolute() {
                return Err(NoPlace::Refused("The editor does not say where this file is."));
            }
            (full, folders.readable.clone())
        } else {
            (own.join(&file.path), vec![own])
        };
        // Links resolved, so neither a link nor `..` leads out of the folders.
        let real = resolved(&full).await;
        let found = match tokio::fs::metadata(&real).await {
            Ok(found) if found.is_file() => found,
            Ok(_) => return Err(NoPlace::Refused("It is not a file.")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(NoPlace::Refused("The file is gone."));
            }
            Err(error) => return Err(error.into()),
        };
        if let Ok(inside) = real.strip_prefix(resolved(&folders.films).await) {
            return in_library(&folders.films_in_library, inside)
                .ok_or(NoPlace::Refused("Its name cannot be written as text."));
        }
        if !resolved_all(&allowed).await.iter().any(|root| real.starts_with(root)) {
            return Err(NoPlace::Refused("It is outside the folders whose files may be sent."));
        }
        let name = self.copy(&real, found.modified()?).await?;
        in_library(&folders.films_in_library, &Path::new(SENT_DIR).join(name))
            .ok_or(NoPlace::Refused("Its name cannot be written as text."))
    }

    /// Copies a file into the films folder under a name made of its bytes, unless it is there already.
    async fn copy(&self, from: &Path, modified: SystemTime) -> Result<String, NoPlace> {
        let kind = from.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
        let Some(kind) = kind.filter(|k| (1..=8).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()))
        else {
            return Err(NoPlace::Refused("The library cannot tell what kind of file it is."));
        };
        let (hash, size) = read_through(from, None, self.ctx.cancel).await?;
        let folder = self.ctx.folders.films.join(SENT_DIR);
        tokio::fs::create_dir_all(&folder).await?;
        let name = format!("{hash}.{kind}");
        let to = folder.join(&name);
        if tokio::fs::metadata(&to).await.is_ok_and(|there| there.len() == size) {
            return Ok(name);
        }
        if !has_room(&folder, size).await? {
            return Err(SuiteError::DiskFull.into());
        }
        // Not a name a library scan takes, so a half-written copy is never read.
        let part = Scratch(folder.join(format!(".send-{hash}-{}.part", self.ctx.job)));
        let mut out = tokio::fs::File::create(&part.0).await?;
        read_through(from, Some(&mut out), self.ctx.cancel).await?;
        out.flush().await?;
        let settled = SystemTime::now().checked_sub(SETTLED).map_or(modified, |before| modified.min(before));
        out.into_std().await.set_modified(settled)?;
        tokio::fs::rename(&part.0, &to).await?;
        Ok(name)
    }

    /// Videos are listed by the scan that follows a bulk ingest run.
    async fn ingest_videos(&mut self, videos: &Placed) -> Result<(), SuiteError> {
        if videos.is_empty() {
            return Ok(());
        }
        let folder = format!("{}/{SENT_DIR}", self.ctx.folders.films_in_library.trim_end_matches('/'));
        // Videos named where they are leave no folder of copies, and the run needs one that is there.
        tokio::fs::create_dir_all(self.ctx.folders.films.join(SENT_DIR)).await?;
        let library = self.report.op_project.clone();
        let asked = Instant::now();
        let mut attempt = 0_u32;
        let run = loop {
            attempt += 1;
            let once = format!("cutroom-send-{}-{attempt}", self.ctx.job);
            // Not dropped half-way: a run that started could not be told from one that did not.
            match self.ctx.writer.start_ingest(&library, &folder, &once).await {
                Ok(run) => break run,
                // One run per library at a time.
                Err(SuiteError::Upstream { status: 409, .. }) if asked.elapsed() < self.ctx.waits.busy => {
                    self.pause().await?;
                }
                Err(error) => return Err(error),
            }
        };
        self.mark_sent(videos);
        self.tell(0.5);
        let mut polls = FailedPolls::default();
        loop {
            self.pause().await?;
            let answer = cancellable(self.ctx.cancel, self.ctx.reader.ingest_run(&library, &run)).await;
            let progress = match answer {
                Err(SuiteError::Cancelled) => return Err(SuiteError::Cancelled),
                answer => polls.take(answer)?,
            };
            let Some(progress) = progress else { continue };
            match progress.status.as_str() {
                "completed" | "completed_with_errors" => return Ok(()),
                "failed" | "cancelled" | "interrupted" => {
                    let why = progress.error.as_deref().map(|e| remote_text(e, TEXT_CHARS)).unwrap_or_default();
                    let message = format!("its ingest run {}. {why}", progress.status).trim_end().to_owned();
                    return Err(SuiteError::Upstream { status: 502, code: "op_ingest_failed".into(), message });
                }
                _ => {}
            }
        }
    }

    /// Photos go in by the batch, which answers with their ids.
    async fn ingest_photos(&mut self, photos: &Placed) -> Result<(), SuiteError> {
        let library = self.report.op_project.clone();
        for batch in photos.chunks(PHOTO_BATCH) {
            // Before the request: one cut off half-way may have arrived.
            self.mark_sent(batch);
            self.tell(0.7);
            let paths: Vec<&str> = batch.iter().map(|(_, at)| at.as_str()).collect();
            let answers = cancellable(self.ctx.cancel, self.ctx.writer.ingest_photos(&library, &paths)).await?;
            for (index, at) in batch {
                let answer = answers.iter().find(|answer| answer.image_path == *at);
                match answer {
                    Some(a) if a.status != "failed" && safe_segment(&a.image_id) => {
                        self.link(*index, &a.image_id).await?;
                        self.mark(*index, SendState::InLibrary, None);
                    }
                    answer => {
                        let why = answer.and_then(|a| a.error.as_deref()).map(|e| remote_text(e, TEXT_CHARS));
                        let why = why.as_deref().unwrap_or("The library did not say what became of it.");
                        self.mark(*index, SendState::Failed, Some(why));
                    }
                }
            }
        }
        Ok(())
    }

    /// Links each video once the library lists its file; one that is not listed in time stays waiting.
    async fn look_up(&mut self, videos: &Placed) -> Result<(), SuiteError> {
        let library = self.report.op_project.clone();
        let asked = Instant::now();
        let mut open: Vec<(usize, &str)> = videos.iter().map(|(index, at)| (*index, at.as_str())).collect();
        while !open.is_empty() {
            let paths: Vec<&str> = open.iter().map(|(_, at)| *at).collect();
            let known = cancellable(self.ctx.cancel, self.ctx.writer.known_paths(&library, &paths)).await?;
            let mut still = Vec::new();
            for (index, at) in open {
                match known.get(at).filter(|image| safe_segment(image)) {
                    Some(image) => self.link(index, image).await?,
                    None => still.push((index, at)),
                }
            }
            open = still;
            self.tell(0.8);
            if asked.elapsed() >= self.ctx.waits.register {
                break;
            }
            if !open.is_empty() {
                self.pause().await?;
            }
        }
        for (index, _) in open {
            self.mark(index, SendState::Waiting, Some(NOT_LISTED));
        }
        Ok(())
    }

    /// Records which library item a media item is, so its facts are read with the next reading.
    async fn link(&mut self, index: usize, image: &str) -> Result<(), SuiteError> {
        let link = SuiteLink {
            project: self.ctx.project.to_owned(),
            media_id: self.report.items[index].media_id.clone(),
            service: LIBRARY_SERVICE.to_owned(),
            remote_id: image.to_owned(),
            op_project: Some(self.report.op_project.clone()),
            created_at: 0,
        };
        self.ctx.store.upsert_suite_links(vec![link]).await.map_err(|e| SuiteError::Internal(e.to_string()))?;
        self.report.items[index].image_id = Some(image.to_owned());
        Ok(())
    }

    /// Reads where each linked video's analysis stands, and asks for those not analysed yet. Asking again would start a
    /// finished analysis over, so only videos without one, or waiting for one, are named.
    async fn analyse(&mut self) -> Result<(), SuiteError> {
        let library = self.report.op_project.clone();
        let mut wanted = Vec::new();
        for index in 0..self.report.items.len() {
            let item = &self.report.items[index];
            // Photos and what was refused have their state already.
            let Some(image) = item.image_id.clone().filter(|_| item.state == SendState::Waiting) else { continue };
            let detail = match cancellable(self.ctx.cancel, self.ctx.reader.video(&library, &image)).await {
                Ok(detail) => detail,
                Err(SuiteError::Upstream { status: 404, .. }) => {
                    self.mark(index, SendState::Failed, Some("The library no longer shows it."));
                    continue;
                }
                Err(error) => return Err(error),
            };
            let words = detail.analysis.as_ref().and_then(|a| a.words.as_deref()).map(|w| remote_text(w, TEXT_CHARS));
            match detail.analysis.as_ref().map(|a| a.state.as_str()) {
                Some("done") => self.mark(index, SendState::Analysed, None),
                Some("refused") => self.mark(index, SendState::Failed, words.as_deref()),
                Some("off") => self.mark(index, SendState::InLibrary, Some("Analysis is switched off there.")),
                Some("analysing") => self.mark(index, SendState::Waiting, words.as_deref()),
                _ => {
                    self.mark(index, SendState::Waiting, words.as_deref());
                    if !wanted.contains(&image) {
                        wanted.push(image);
                    }
                }
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let images: Vec<&str> = wanted.iter().map(String::as_str).collect();
        let once = format!("cutroom-send-{}", self.ctx.job);
        cancellable(self.ctx.cancel, self.ctx.writer.analyse(&library, &images, &once)).await
    }
}

/// A path below the films folder as the library sees it.
fn in_library(films: &str, inside: &Path) -> Option<String> {
    let mut at = films.trim_end_matches('/').to_owned();
    for part in inside.components() {
        let Component::Normal(name) = part else { return None };
        at.push('/');
        at.push_str(name.to_str()?);
    }
    Some(at)
}

/// Reads a whole file, into `out` when one is given: its SHA-256 and length.
async fn read_through(
    file: &Path,
    mut out: Option<&mut tokio::fs::File>,
    cancel: &CancellationToken,
) -> Result<(String, u64), SuiteError> {
    let mut file = tokio::fs::File::open(file).await?;
    let mut chunk = vec![0_u8; 1024 * 1024];
    let (mut hash, mut length) = (Sha256::new(), 0_u64);
    loop {
        if cancel.is_cancelled() {
            return Err(SuiteError::Cancelled);
        }
        let read = file.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        hash.update(&chunk[..read]);
        length += read as u64;
        if let Some(out) = out.as_deref_mut() {
            out.write_all(&chunk[..read]).await?;
        }
    }
    let name = hash.finalize().iter().fold(String::new(), |mut name, byte| {
        let _ = write!(name, "{byte:02x}");
        name
    });
    Ok((name, length))
}
