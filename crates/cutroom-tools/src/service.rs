//! What each tool does: ask the engine and the server, and keep the answer short.

use std::sync::Arc;

use cutroom_core::id::safe_segment;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::engine::{self, Activity, Engine, Media, ProjectView, Skill, Summary, Task};
use crate::error::ToolError;
use crate::host::{
    FILM_JOB_KIND, FilmQuality, HostError, HostJob, LibraryFound, LibrarySearch, ModelChoice, PULL_JOB_KIND, ToolsHost,
};
use crate::text::{EXCERPT, NAME, excerpt};
use crate::wire::{
    EditStarted, ExportList, ExportStarted, JobLine, MediaCounts, NewProject, ProjectLine, ProjectLinks, ProjectList,
    ProjectMade, ProjectStatus, PullItems, PullStarted, ReelStarted, Reviews, StartEdit, StartReel, TaskLine,
};

/// Projects in a page when the caller names no limit, and the most a page holds.
const PROJECTS: (u32, u32) = (20, 50);
/// Exports answered when the caller names no limit, and the most.
const EXPORTS: (u32, u32) = (10, 25);
/// Most file names, activities and requests in a status.
const LINES: usize = 10;
/// Most jobs in a status.
const JOBS: u32 = 10;
/// Newest waiting edits described in a status.
const REVIEWS: usize = 5;
/// Longest instruction taken.
const INSTRUCTION_MAX: usize = 4000;
/// Most unfinished requests a project may hold before the tools refuse another.
const WAITING_MAX: usize = 10;
/// Task kinds a person asks for. The engine's own checks and transcriptions are not listed.
const REQUEST_KINDS: [&str; 3] = ["edit", "note", "revise"];
/// Task states that are not over.
const OPEN_STATES: [&str; 4] = ["queued", "claimed", "running", "waiting_for_user"];

fn bounded(limit: Option<u32>, (default, max): (u32, u32)) -> Result<u32, ToolError> {
    let limit = limit.unwrap_or(default);
    if (1..=max).contains(&limit) { Ok(limit) } else { Err(ToolError::Invalid(format!("limit must be 1 to {max}"))) }
}

fn engine<S: ToolsHost>(host: &S) -> Result<Engine<'_>, ToolError> {
    Engine::new(&host.tools().inner.http, host.engine())
}

fn activity(list: &[Activity]) -> Vec<String> {
    list.iter()
        .take(LINES)
        .map(|a| {
            let what = excerpt(&a.kind, NAME);
            match (a.paused, a.fraction) {
                (true, _) => format!("{what} (paused)"),
                (false, Some(f)) => format!("{what} {}%", percent(f)),
                (false, None) => what,
            }
        })
        .collect()
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0..=100 first")]
fn percent(fraction: f64) -> u8 {
    (fraction.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a video length, never negative")]
fn seconds(duration: Option<f64>) -> Option<u64> {
    duration.map(|d| d.max(0.0).round() as u64)
}

fn link<S: ToolsHost>(host: &S, path: &str) -> String {
    format!("{}{path}", host.tools().inner.public_url.as_deref().unwrap_or_default())
}

fn project_line(s: Summary) -> ProjectLine {
    ProjectLine {
        name: excerpt(&s.name, NAME),
        duration_seconds: seconds(s.duration),
        media_count: s.media_count,
        pending_reviews: s.pending_changes,
        activity: activity(&s.activity),
        updated_at: s.updated_at,
        project_id: s.id,
    }
}

fn job_line(job: HostJob) -> JobLine {
    // Only the file or folder name of a result: the rest may hold paths.
    let file = job.result.as_ref().and_then(|r| r.get("film").or_else(|| r.get("folder"))?.as_str());
    let file = file.and_then(|f| f.rsplit(['/', '\\']).next()).map(|f| excerpt(f, NAME));
    JobLine {
        job_id: job.id,
        kind: job.kind,
        project_id: job.project,
        state: job.state,
        progress_percent: percent(job.progress),
        file,
        error: job.error.map(|e| excerpt(&e, EXCERPT)),
        updated_at: job.updated_at,
    }
}

pub(crate) async fn list_projects<S: ToolsHost>(
    host: &S,
    search: Option<String>,
    cursor: Option<String>,
    limit: Option<u32>,
) -> Result<ProjectList, ToolError> {
    let limit = bounded(limit, PROJECTS)? as usize;
    let mut projects = engine(host)?.projects().await?;
    let search = search.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    projects.retain(|p| !p.archived && search.as_ref().is_none_or(|s| p.name.to_lowercase().contains(s)));
    projects.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    let start = match cursor.filter(|c| !c.is_empty()) {
        None => 0,
        Some(cursor) => match projects.iter().position(|p| p.id == cursor) {
            Some(at) => at + 1,
            None => return Err(ToolError::Invalid("unknown cursor".into())),
        },
    };
    let more = projects.len() > start + limit;
    let items: Vec<ProjectLine> = projects.into_iter().skip(start).take(limit).map(project_line).collect();
    let next_cursor = if more { items.last().map(|p| p.project_id.clone()) } else { None };
    Ok(ProjectList { items, next_cursor })
}

fn media_counts(media: &[Media]) -> MediaCounts {
    let mut counts = MediaCounts::default();
    for item in media {
        match item.kind.as_str() {
            "video" => counts.video += 1,
            "audio" => counts.audio += 1,
            "image" => counts.image += 1,
            _ => counts.other += 1,
        }
        counts.missing += u64::from(item.missing);
    }
    counts.names = media.iter().take(LINES).map(|m| excerpt(&m.name, NAME)).collect();
    counts
}

async fn summary(engine: &Engine<'_>, project: &str) -> Result<Summary, ToolError> {
    engine::id(project, "project")?;
    let found = engine.projects().await?.into_iter().find(|p| p.id == project);
    found.ok_or_else(|| ToolError::NotFound("such project".into()))
}

fn open_requests(tasks: &[Task]) -> impl Iterator<Item = &Task> {
    tasks.iter().filter(|t| REQUEST_KINDS.contains(&t.kind.as_str()) && OPEN_STATES.contains(&t.state.as_str()))
}

fn task_line(task: &Task) -> TaskLine {
    TaskLine {
        task_id: task.id.clone(),
        state: task.state.clone(),
        request: excerpt(task.request(), EXCERPT),
        question: task.question.as_deref().filter(|_| task.state == "waiting_for_user").map(|q| excerpt(q, EXCERPT)),
    }
}

pub(crate) async fn project_status<S: ToolsHost>(host: &S, project: &str) -> Result<ProjectStatus, ToolError> {
    let engine = engine(host)?;
    let found = summary(&engine, project).await?;
    let view = engine.project(project).await?;
    let mut changes = engine.ready_changes(project).await?;
    changes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let mut tasks = engine.tasks(project).await?;
    tasks.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let jobs = host.active_jobs(project, JOBS).await?;
    Ok(ProjectStatus {
        name: excerpt(&found.name, NAME),
        duration_seconds: seconds(found.duration),
        activity: activity(&found.activity),
        media: media_counts(&view.media),
        pending_reviews: Reviews {
            count: found.pending_changes,
            newest: changes.iter().take(REVIEWS).map(|c| excerpt(&c.description, EXCERPT)).collect(),
        },
        assistant_requests: open_requests(&tasks).take(LINES).map(task_line).collect(),
        jobs: jobs.into_iter().take(JOBS as usize).map(job_line).collect(),
        link: link(host, &format!("/p/{project}")),
        project_id: found.id,
    })
}

pub(crate) async fn recent_exports<S: ToolsHost>(
    host: &S,
    project: Option<String>,
    limit: Option<u32>,
) -> Result<ExportList, ToolError> {
    let limit = bounded(limit, EXPORTS)?;
    let project = project.filter(|p| !p.is_empty());
    if let Some(project) = &project {
        engine::id(project, "project")?;
    }
    let jobs = host.export_jobs(project.as_deref(), limit).await?;
    Ok(ExportList { items: jobs.into_iter().take(limit as usize).map(job_line).collect() })
}

/// The enabled skill a person means by `wanted`, with or without its leading `/`.
fn find_skill<'a>(skills: &'a [Skill], wanted: &str) -> Result<&'a Skill, ToolError> {
    let wanted = wanted.trim().trim_start_matches('/').to_lowercase();
    let on = || skills.iter().filter(|s| s.enabled);
    on().find(|s| s.name == wanted)
        .or_else(|| on().find(|s| s.bundled_name.as_deref() == Some(wanted.as_str())))
        .ok_or_else(|| {
            let names: Vec<String> = on().take(30).map(|s| excerpt(&s.name, NAME)).collect();
            ToolError::Invalid(format!("There is no skill of that name. The skills are: {}.", names.join(", ")))
        })
}

/// The body of the engine's `POST /projects/:id/tasks`.
fn task_body(model: &ModelChoice, instruction: &str, skill: Option<&Skill>) -> Result<serde_json::Value, ToolError> {
    let failed = |e: serde_json::Error| ToolError::Engine(e.to_string());
    let mut body = serde_json::to_value(model).map_err(failed)?;
    body["kind"] = "edit".into();
    body["instruction"] = instruction.into();
    if let Some(skill) = skill {
        body["context"] = serde_json::json!({ "skillIds": [skill.id] });
    }
    Ok(body)
}

/// Runs what looks for earlier work and starts new work, one call at a time. It runs in a task of its own: a client that
/// disconnects makes axum drop the handler at its await, which must not come between a start and what a repeat of the
/// call finds it by. The wait for the turn is the caller's, so there is at most one such task.
async fn alone<S, A, F>(host: &S, work: impl FnOnce(S) -> F) -> Result<A, ToolError>
where
    S: ToolsHost,
    A: Send + 'static,
    F: Future<Output = Result<A, ToolError>> + Send + 'static,
{
    let turn = Arc::clone(&host.tools().inner.starting).lock_owned().await;
    let work = work(host.clone());
    let run = async move {
        let _turn = turn;
        work.await
    };
    tokio::spawn(run).await.unwrap_or_else(|e| Err(ToolError::store(&e)))
}

pub(crate) async fn start_edit<S: ToolsHost>(
    host: &S,
    project: &str,
    request: StartEdit,
) -> Result<EditStarted, ToolError> {
    let project = project.to_owned();
    alone(host, |host| async move { queue_edit(&host, &project, request).await }).await
}

/// Puts an edit request with the engine. The caller runs it [`alone`].
async fn queue_edit<S: ToolsHost>(host: &S, project: &str, request: StartEdit) -> Result<EditStarted, ToolError> {
    let said = request.instruction.trim();
    if said.is_empty() || said.chars().count() > INSTRUCTION_MAX {
        return Err(ToolError::Invalid(format!("The instruction is 1 to {INSTRUCTION_MAX} characters.")));
    }
    let engine = engine(host)?;
    let view: ProjectView = engine.project(project).await?;
    let skill = match request.skill.as_deref().filter(|s| !s.trim().is_empty()) {
        None => None,
        Some(wanted) => Some(find_skill(&engine.skills(project).await?, wanted)?.clone()),
    };
    // Scarlet reads `/name` from the words as well as the skill ids, and its own app sends both.
    let instruction = match &skill {
        Some(skill) if !said.contains(&format!("/{}", skill.name)) => format!("/{} {said}", skill.name),
        _ => said.to_owned(),
    };
    let model = match view.chat_model {
        Some(model) => model,
        None => host.default_model().await.ok_or(ToolError::NoModel)?,
    };
    let body = task_body(&model, &instruction, skill.as_ref())?;

    let tasks = engine.tasks(project).await?;
    let waiting = open_requests(&tasks).find(|t| t.request() == instruction);
    let already_waiting = waiting.is_some();
    let task = match waiting {
        Some(task) => (task.id.clone(), task.state.clone(), task.agent.clone()),
        None if open_requests(&tasks).count() >= WAITING_MAX => return Err(ToolError::TooManyWaiting),
        None => {
            let task = engine.create_task(project, &body).await?;
            (task.id, task.state, task.agent)
        }
    };
    let (task_id, state, assistant) = task;
    let message = if already_waiting {
        "That request is already with the assistant, so nothing new was started."
    } else {
        "The assistant has the request. Its edits wait in OpenCutRoom for the owner to keep or reject."
    };
    Ok(EditStarted {
        task_id,
        state,
        assistant,
        already_waiting,
        message: message.into(),
        link: link(host, &format!("/p/{project}")),
    })
}

pub(crate) async fn export_film<S: ToolsHost>(
    host: &S,
    project: &str,
    quality: FilmQuality,
) -> Result<ExportStarted, ToolError> {
    let view = engine(host)?.project(project).await?;
    let Some(version) = view.head else {
        return Err(ToolError::Invalid("This project has no video to export yet.".into()));
    };
    let project = project.to_owned();
    let find_or_start = |host: S| async move {
        let running = host.export_jobs(Some(&project), EXPORTS.1).await?;
        match running.into_iter().find(|j| j.kind == FILM_JOB_KIND && j.state.is_active()) {
            Some(job) => Ok((job, true)),
            None => Ok((host.start_film_export(&project, &version, quality).await?, false)),
        }
    };
    let (job, already_running) = alone(host, find_or_start).await?;
    let message = if already_running {
        "A film of this project is already being made, so nothing new was started."
    } else {
        "The film is being made. Ask for recent exports to see how far it is."
    };
    Ok(ExportStarted { job: job_line(job), already_running, message: message.into() })
}

pub(crate) async fn project_links<S: ToolsHost>(host: &S, project: &str) -> Result<ProjectLinks, ToolError> {
    // Ask the engine first: a link to a project that does not exist helps nobody.
    engine(host)?.project(project).await?;
    let note = host.tools().inner.public_url.is_none().then(|| {
        "These are paths only: add them to the address OpenCutRoom is opened on (CUTROOM_PUBLIC_URL sets it).".into()
    });
    Ok(ProjectLinks {
        editor: link(host, &format!("/p/{project}")),
        export: link(host, &format!("/p/{project}/export")),
        note,
    })
}

/// Library items one pull or one search takes.
const ITEMS: (u32, u32) = (20, 20);
/// Longest search words.
const WORDS_MAX: usize = 500;
/// The skill a reel is made with.
const REEL_SKILL: &str = "prompt-reel";

/// Runs `start` once for one key and request id: a repeat gets the first answer, marked, and starts nothing.
async fn once<S, A, F>(
    host: &S,
    key: i64,
    request_id: String,
    asked: (&str, &impl Serialize),
    repeated: impl FnOnce(&mut A) + Send + 'static,
    start: impl FnOnce(S) -> F + Send + 'static,
) -> Result<A, ToolError>
where
    S: ToolsHost,
    A: Serialize + DeserializeOwned + Send + 'static,
    F: Future<Output = Result<A, ToolError>> + Send + 'static,
{
    if !(8..=64).contains(&request_id.len()) || !safe_segment(&request_id) {
        return Err(ToolError::Invalid("request_id must be 8 to 64 letters, digits or dashes.".into()));
    }
    let asked = serde_json::to_vec(&asked).map_err(|e| ToolError::store(&e))?;
    let asked: [u8; 32] = Sha256::digest(asked).into();
    let recall_or_start = move |host: S| async move {
        let keys = host.tools().keys().clone();
        if let Some((before, answer)) = keys.recall(key, &request_id).await? {
            if before != asked {
                return Err(ToolError::Invalid(
                    "That request_id was used for something else. Use a new one for a new request.".into(),
                ));
            }
            let mut answer: A = serde_json::from_str(&answer).map_err(|e| ToolError::store(&e))?;
            repeated(&mut answer);
            return Ok(answer);
        }
        let answer = start(host).await?;
        let kept = serde_json::to_string(&answer).map_err(|e| ToolError::store(&e))?;
        // The work has started; failing to note it must not say otherwise.
        if let Err(error) = keys.remember(key, &request_id, asked, kept).await {
            tracing::warn!(%error, "could not note a tool request");
        }
        Ok(answer)
    };
    alone(host, recall_or_start).await
}

pub(crate) async fn create_project<S: ToolsHost>(
    host: &S,
    key: i64,
    request: NewProject,
) -> Result<ProjectMade, ToolError> {
    let name = request.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > NAME || name.chars().any(char::is_control) {
        return Err(ToolError::Invalid(format!("A project name is 1 to {NAME} characters.")));
    }
    let asked = name.clone();
    let make = |host: S| async move {
        let project_id = engine(&host)?.create_project(&name).await?;
        let link = link(&host, &format!("/p/{project_id}"));
        Ok(ProjectMade { project_id, link, already_started: false })
    };
    once(host, key, request.request_id, ("create", &asked), |a: &mut ProjectMade| a.already_started = true, make).await
}

fn day(value: Option<String>) -> Result<Option<String>, ToolError> {
    let Some(value) = value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()) else { return Ok(None) };
    let shaped = value.len() == 10
        && value.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if shaped { Ok(Some(value)) } else { Err(ToolError::Invalid("Write a day as 2026-06-14.".into())) }
}

pub(crate) async fn find_library<S: ToolsHost>(
    host: &S,
    words: Option<String>,
    from: Option<String>,
    to: Option<String>,
    library: Option<String>,
    limit: Option<u32>,
) -> Result<LibraryFound, ToolError> {
    let words = words.unwrap_or_default().trim().to_owned();
    if words.chars().count() > WORDS_MAX {
        return Err(ToolError::Invalid("The search text is too long.".into()));
    }
    let (from, to) = (day(from)?, day(to)?);
    if words.is_empty() && from.is_none() && to.is_none() {
        return Err(ToolError::Invalid("Give words to search for, or a first or last day.".into()));
    }
    let library = library.filter(|l| !l.is_empty());
    let limit = bounded(limit, ITEMS)?;
    let mut found = host.find_library(LibrarySearch { words, from, to, library, limit }).await?;
    found.items.truncate(limit as usize);
    for item in &mut found.items {
        item.name = excerpt(&item.name, NAME);
    }
    Ok(found)
}

pub(crate) async fn pull_items<S: ToolsHost>(
    host: &S,
    key: i64,
    project: &str,
    request: PullItems,
) -> Result<PullStarted, ToolError> {
    let PullItems { ids, library, request_id } = request;
    let library = library.filter(|l| !l.is_empty());
    if !(1..=ITEMS.1 as usize).contains(&ids.len()) || !ids.iter().chain(&library).all(|id| safe_segment(id)) {
        return Err(ToolError::Invalid(format!("Give 1 to {} ids from cutroom_find_library.", ITEMS.1)));
    }
    // Ask the engine first: nothing is copied into a project that does not exist.
    engine(host)?.project(project).await?;
    let project_id = project.to_owned();
    let asked = (project_id.clone(), library.clone(), ids.clone());
    let pull = |host: S| async move {
        let job_id = host.pull_items(&project_id, library, ids).await?;
        let link = link(&host, &format!("/p/{project_id}"));
        Ok(PullStarted { job_id, project_id, link, already_started: false })
    };
    once(host, key, request_id, ("pull", &asked), |a: &mut PullStarted| a.already_started = true, pull).await
}

pub(crate) async fn start_reel<S: ToolsHost>(
    host: &S,
    key: i64,
    project: &str,
    request: StartReel,
) -> Result<ReelStarted, ToolError> {
    engine::id(project, "project")?;
    let StartReel { instruction, request_id } = request;
    let project = project.to_owned();
    let asked = (project.clone(), instruction.clone());
    let reel = |host: S| async move {
        let jobs = host.active_jobs(&project, JOBS).await?;
        if jobs.iter().any(|j| j.kind == PULL_JOB_KIND) {
            return Err(
                HostError::Refused("The files are still being copied. Try again when they are in.".into()).into()
            );
        }
        let edit = StartEdit { instruction, skill: Some(REEL_SKILL.into()) };
        let started = queue_edit(&host, &project, edit).await?;
        Ok(ReelStarted {
            task_id: started.task_id,
            assistant: started.assistant,
            link: started.link,
            already_started: started.already_waiting,
        })
    };
    once(host, key, request_id, ("reel", &asked), |a: &mut ReelStarted| a.already_started = true, reel).await
}
