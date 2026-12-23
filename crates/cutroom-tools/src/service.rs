//! What each tool does: ask the engine and the server, and keep the answer short.

use crate::engine::{self, Activity, Engine, Media, ProjectView, Skill, Summary, Task};
use crate::error::ToolError;
use crate::host::{FILM_JOB_KIND, FilmQuality, HostJob, ModelChoice, ToolsHost};
use crate::text::{EXCERPT, NAME, excerpt};
use crate::wire::{
    EditStarted, ExportList, ExportStarted, JobLine, MediaCounts, ProjectLine, ProjectLinks, ProjectList,
    ProjectStatus, Reviews, StartEdit, TaskLine,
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

pub(crate) async fn start_edit<S: ToolsHost>(
    host: &S,
    project: &str,
    request: StartEdit,
) -> Result<EditStarted, ToolError> {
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

    let _starting = host.tools().inner.starting.lock().await;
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
    let _starting = host.tools().inner.starting.lock().await;
    let running = host.export_jobs(Some(project), EXPORTS.1).await?;
    let running = running.into_iter().find(|j| j.kind == FILM_JOB_KIND && j.state.is_active());
    let already_running = running.is_some();
    let job = match running {
        Some(job) => job,
        None => host.start_film_export(project, &version, quality).await?,
    };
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
