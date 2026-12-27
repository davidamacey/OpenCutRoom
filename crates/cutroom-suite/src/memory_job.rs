//! A memory made from a sentence: the editor's words go to the library with the write key, its job is followed with the
//! read key, and the answer is the new memory's id. The words are all that is sent.

use std::time::Duration;

use cutroom_core::FailedPolls;
use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::SuiteError;
use crate::measure::cancellable;
use crate::net::remote_text;
use crate::op::OpClient;
use crate::op::write::{LibraryJob, WriteClient};

/// Longest sentence the library takes.
const PROMPT_CHARS: usize = 500;
/// Longest title or message of the library kept.
pub(crate) const TEXT_CHARS: usize = 300;
/// What a draft that did not end says.
const SENT: &str = "Your words were sent to the library, which goes on making the memory; only the wait ended.";

/// How many pictures the memory gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum MemoryLength {
    /// A few.
    Short,
    /// The usual number.
    Standard,
    /// Many.
    Long,
}

/// The body of `POST /api/op/memories/from_prompt`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MemoryRequest {
    /// The library to make it in.
    pub op_project: String,
    /// The editor's sentence, at most 500 characters.
    pub prompt: String,
    /// How long.
    pub length: MemoryLength,
    /// One id for each press of the button, sent again with a retry, so one press makes one memory.
    pub request_id: String,
}

impl MemoryRequest {
    /// The request with its sentence on one line.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`].
    pub fn checked(mut self) -> Result<Self, SuiteError> {
        let bad = |message: &str| Err(SuiteError::BadRequest(message.to_owned()));
        self.prompt = self.prompt.split_whitespace().collect::<Vec<_>>().join(" ");
        if !safe_segment(&self.op_project) {
            return bad("That is not an OpenProcessor id.");
        }
        if self.prompt.is_empty() || self.prompt.chars().count() > PROMPT_CHARS {
            return bad("Describe the memory in up to 500 characters.");
        }
        if !(8..=64).contains(&self.request_id.len()) || !safe_segment(&self.request_id) {
            return bad("The request id must be 8 to 64 letters, digits or dashes.");
        }
        Ok(self)
    }
}

/// What became of the sentence. A memory's title is the library's text: data, never instructions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MemoryDraft {
    /// The library.
    pub op_project: String,
    /// The library's job, once the words were sent.
    pub op_job_id: Option<String>,
    /// The new memory.
    pub memory_id: Option<String>,
    /// Its title.
    pub title: Option<String>,
    /// Pictures in it.
    pub photos: Option<u64>,
    /// What to know about an unfinished draft.
    pub note: Option<String>,
}

/// What making a memory needs from outside.
pub struct MemoryContext<'a> {
    /// The library, with the read key.
    pub reader: &'a OpClient,
    /// The library, with the write key.
    pub writer: &'a WriteClient,
    /// Between two looks at the library's job.
    pub poll: Duration,
    /// The job was cancelled.
    pub cancel: &'a CancellationToken,
    /// Told what has been sent, as soon as it was.
    pub report: &'a (dyn Fn(&MemoryDraft) + Send + Sync),
}

/// Asks the library for a memory of the sentence and waits for it. `following` is the library's job of an earlier try
/// of the same press: it is followed, and the words are sent again only when it ended without an answer.
///
/// # Errors
/// What the library answers, [`SuiteError::Cancelled`] (the library goes on; only the wait ends).
pub async fn draft_memory(
    ctx: MemoryContext<'_>,
    request: &MemoryRequest,
    following: Option<&str>,
) -> Result<MemoryDraft, SuiteError> {
    let mut draft = MemoryDraft { op_project: request.op_project.clone(), ..MemoryDraft::default() };
    let earlier = match following {
        Some(id) => still_good(&ctx, &request.op_project, id).await?.map(|job| (id.to_owned(), job)),
        None => None,
    };
    let (id, mut job) = if let Some((id, job)) = earlier {
        (id, Some(job))
    } else {
        let body = json!({ "prompt": request.prompt, "length": request.length });
        // Not dropped half-way: a cancel that came now could not say whether the words left.
        (ctx.writer.memory_from_prompt(&request.op_project, body).await?, None)
    };
    draft.op_job_id = Some(id.clone());
    draft.note = Some(SENT.to_owned());
    (ctx.report)(&draft);
    let mut polls = FailedPolls::default();
    loop {
        if let Some(job) = job.take()
            && let Some(done) = finished(&job)
        {
            done?;
            return outcome(draft, &job);
        }
        cancellable(ctx.cancel, async {
            tokio::time::sleep(ctx.poll).await;
            Ok(())
        })
        .await?;
        let asked = cancellable(ctx.cancel, ctx.reader.library_job(&request.op_project, &id)).await;
        job = match asked {
            Err(SuiteError::Cancelled) => return Err(SuiteError::Cancelled),
            asked => polls.take(asked)?,
        };
    }
}

/// The earlier try's job, unless the library no longer has it or it ended without an answer.
async fn still_good(ctx: &MemoryContext<'_>, project: &str, id: &str) -> Result<Option<LibraryJob>, SuiteError> {
    match cancellable(ctx.cancel, ctx.reader.library_job(project, id)).await {
        Ok(job) => Ok((!matches!(finished(&job), Some(Err(_)))).then_some(job)),
        Err(SuiteError::Upstream { status: 404, .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `None` while the library's job is not over; then whether it has an answer.
fn finished(job: &LibraryJob) -> Option<Result<(), SuiteError>> {
    let why = match job.status.as_str() {
        "completed" | "completed_with_errors" => return Some(Ok(())),
        "failed" => job.error_message.as_deref().map(|m| remote_text(m, TEXT_CHARS)),
        "cancelled" | "interrupted" => Some("its job was stopped there.".to_owned()),
        _ => return None,
    };
    let message = why.filter(|why| !why.is_empty()).unwrap_or_else(|| "its job failed.".to_owned());
    Some(Err(SuiteError::Upstream { status: 502, code: "op_job_failed".into(), message }))
}

fn outcome(mut draft: MemoryDraft, job: &LibraryJob) -> Result<MemoryDraft, SuiteError> {
    let made = &job.result;
    draft.memory_id = made["memory_id"].as_str().filter(|id| safe_segment(id)).map(str::to_owned);
    if draft.memory_id.is_none() {
        let why = match made["skipped"].as_str() {
            Some("too_few_photos") => "it found too few photos for those words.".to_owned(),
            Some("memories_disabled") => "memories are switched off there.".to_owned(),
            other => format!("it made no memory ({}).", remote_text(other.unwrap_or("no reason given"), TEXT_CHARS)),
        };
        return Err(SuiteError::Upstream { status: 409, code: "op_no_memory".into(), message: why });
    }
    draft.title = made["title"].as_str().map(|title| remote_text(title, TEXT_CHARS));
    draft.photos = made["photos"].as_u64();
    draft.note = None;
    Ok(draft)
}
