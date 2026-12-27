//! What the tools take and answer. Small and plain on purpose: a chat model reads every word of it.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::host::{FilmQuality, JobState};

/// One project in the list.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectLine {
    /// Id for the other tools.
    pub project_id: String,
    /// The project's name.
    pub name: String,
    /// Length of the video in seconds, once there is one.
    pub duration_seconds: Option<u64>,
    /// Files imported.
    pub media_count: u64,
    /// Edits waiting for the owner to keep or reject.
    pub pending_reviews: u64,
    /// What the project is busy with, for example "importing 40%".
    pub activity: Vec<String>,
    /// When it last changed.
    pub updated_at: Option<String>,
}

/// Projects, most recently changed first.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectList {
    /// The projects.
    pub items: Vec<ProjectLine>,
    /// Pass back as `cursor` for more; `null` when there are no more.
    pub next_cursor: Option<String>,
}

/// The imported files, counted.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct MediaCounts {
    /// Video files.
    pub video: u64,
    /// Sound files.
    pub audio: u64,
    /// Pictures.
    pub image: u64,
    /// Anything else, for example graphics.
    pub other: u64,
    /// Files whose original cannot be found.
    pub missing: u64,
    /// Some of the file names.
    pub names: Vec<String>,
}

/// Edits waiting for a decision.
#[derive(Debug, Serialize, ToSchema)]
pub struct Reviews {
    /// How many wait.
    pub count: u64,
    /// What the newest ones did.
    pub newest: Vec<String>,
}

/// One request the assistant is working on or holding.
#[derive(Debug, Serialize, ToSchema)]
pub struct TaskLine {
    /// Id of the request.
    pub task_id: String,
    /// `queued`, `claimed`, `running` or `waiting_for_user`.
    pub state: String,
    /// The start of what was asked.
    pub request: String,
    /// The assistant's question, when it waits for an answer (answered in `OpenCutRoom`).
    pub question: Option<String>,
}

/// One job: an export, a generation, a pull from the library.
#[derive(Debug, Serialize, ToSchema)]
pub struct JobLine {
    /// Id of the job.
    pub job_id: String,
    /// What it is, for example `film_export`.
    pub kind: String,
    /// The project it belongs to.
    pub project_id: Option<String>,
    /// Where it is.
    pub state: JobState,
    /// 0 to 100.
    pub progress_percent: u8,
    /// The finished film or folder name.
    pub file: Option<String>,
    /// Why it failed.
    pub error: Option<String>,
    /// When it last changed (Unix milliseconds).
    pub updated_at: i64,
}

/// Everything going on in one project.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectStatus {
    /// Id of the project.
    pub project_id: String,
    /// Its name.
    pub name: String,
    /// Length of the video in seconds.
    pub duration_seconds: Option<u64>,
    /// Importing, transcribing and so on.
    pub activity: Vec<String>,
    /// The imported files.
    pub media: MediaCounts,
    /// Edits waiting for the owner.
    pub pending_reviews: Reviews,
    /// Requests the assistant has not finished.
    pub assistant_requests: Vec<TaskLine>,
    /// Queued and running jobs.
    pub jobs: Vec<JobLine>,
    /// Where to open the project.
    pub link: String,
}

/// Recent exports, newest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExportList {
    /// The export jobs.
    pub items: Vec<JobLine>,
}

/// An editing request.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StartEdit {
    /// What to do, in plain words, as the person said it.
    pub instruction: String,
    /// Optional skill to use, by name, for example `vertical-short`.
    #[schema(nullable = false)]
    pub skill: Option<String>,
}

/// The answer to an editing request.
#[derive(Debug, Serialize, ToSchema)]
pub struct EditStarted {
    /// Id of the request.
    pub task_id: String,
    /// Its state now.
    pub state: String,
    /// The assistant that will do it.
    pub assistant: String,
    /// True when the same request was already waiting and nothing new was started.
    pub already_waiting: bool,
    /// What happens next.
    pub message: String,
    /// Where to follow and review it.
    pub link: String,
}

/// A film export.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ExportFilm {
    /// `compressed`, `high` (the default) or `original`.
    #[schema(inline, nullable = false)]
    pub quality: Option<FilmQuality>,
}

/// The answer to a film export.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExportStarted {
    /// The export job.
    pub job: JobLine,
    /// True when a film export of this project was already under way and nothing new was started.
    pub already_running: bool,
    /// What happens next.
    pub message: String,
}

/// Where to open a project.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectLinks {
    /// The editor: player, reviews, chat and timeline.
    pub editor: String,
    /// The export page.
    pub export: String,
    /// Said when the links are only paths.
    pub note: Option<String>,
}

/// A project to make.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewProject {
    /// Name of the project, 1 to 80 characters.
    pub name: String,
    /// A new id of 8 to 64 letters, digits or dashes for each thing asked for; send it again when retrying.
    pub request_id: String,
}

/// The new project.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProjectMade {
    /// Id for the other tools.
    pub project_id: String,
    /// Where to open it.
    pub link: String,
    /// True when this request id was answered before and nothing new was made.
    pub already_started: bool,
}

/// Library items to copy into a project.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PullItems {
    /// 1 to 20 ids from `cutroom_find_library`.
    pub ids: Vec<String>,
    /// The `library` that `cutroom_find_library` answered; the default library when absent.
    #[schema(nullable = false)]
    pub library: Option<String>,
    /// A new id of 8 to 64 letters, digits or dashes for each thing asked for; send it again when retrying.
    pub request_id: String,
}

/// A copy under way.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PullStarted {
    /// The job; `cutroom_project_status` shows how far it is.
    pub job_id: String,
    /// The project it copies into.
    pub project_id: String,
    /// Where to open it.
    pub link: String,
    /// True when this request id was answered before and nothing new was started.
    pub already_started: bool,
}

/// A reel to make.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StartReel {
    /// What the reel should be, in the person's own words.
    pub instruction: String,
    /// A new id of 8 to 64 letters, digits or dashes for each thing asked for; send it again when retrying.
    pub request_id: String,
}

/// The reel request.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ReelStarted {
    /// Id of the request.
    pub task_id: String,
    /// The assistant that will do it.
    pub assistant: String,
    /// Where to follow and review it.
    pub link: String,
    /// True when this request id was answered before, or the same request was already waiting.
    pub already_started: bool,
}
