//! The job that fills in the facts: it asks the library about the items pulled from it, measures the other videos, and
//! tells the engine what the library knows of each file.

use std::collections::{BTreeSet, HashMap};

use cutroom_core::store::suite_links::{LibraryFacts, LinkedFacts};
use cutroom_core::{Store, now_ms};
use serde::Serialize;

use super::{Due, Known, LIBRARY_SERVICE, known, project_media, stored};
use crate::measure::{self, EngineReads, Measured, Tools};
use crate::op::wire::{MediaKind, VideoDetail, VideoPeople};
use crate::privacy::{self, SpeechLine, VideoAnalysis};
use crate::{OpClient, SuiteError};

/// Most library items one job asks about, and most videos it measures.
const MAX_READ: usize = 200;
const MAX_MEASURED: usize = 20;
/// Most lines and characters kept of what is said in one video.
const MAX_SPEECH_LINES: usize = 2000;
const MAX_SPEECH_CHARS: usize = 60_000;

/// What a facts job needs from outside.
pub struct FactsContext<'a, E> {
    /// The library, when one is set up.
    pub client: Option<&'a OpClient>,
    /// The engine, `ffmpeg` and the imports folder.
    pub tools: Tools<'a, E>,
    /// Our records.
    pub store: &'a Store,
    /// The engine project.
    pub project: &'a str,
    /// Told how much is done, 0 to 1, and the name of the item being read.
    pub progress: &'a (dyn Fn(f64, Option<String>) + Send + Sync),
}

/// What a facts job did.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct FactsResult {
    /// Items the library was asked about.
    pub read: usize,
    /// Videos measured.
    pub measured: usize,
    /// Items that could not be read this time.
    pub failed: usize,
}

/// Fills in what is missing of a project's facts: at most 200 items from the library and 20 measured videos at a time,
/// so that a job ends; the next look at the facts starts another one. Then tells the engine about at most 200 of them.
///
/// # Errors
/// The library or the engine failing in a way every later item would meet too, or every single item failing.
pub async fn run_facts<E: EngineReads>(ctx: FactsContext<'_, E>) -> Result<FactsResult, SuiteError> {
    let media = project_media(ctx.tools.engine, ctx.project).await?;
    let now = now_ms();
    let known = known(ctx.store, ctx.project, media).await?;
    let due = |what| known.iter().filter(move |k| k.due(ctx.client.is_some(), now) == Some(what));
    let library: Vec<&Known> = due(Due::Library).take(MAX_READ).collect();
    let videos: Vec<&Known> = due(Due::Measure).take(MAX_MEASURED).collect();
    let total = library.len() + videos.len();
    let mut result = FactsResult::default();
    let mut last_error = None;
    let mut visible: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut default_library = None;
    for (done, item) in library.into_iter().chain(videos).enumerate() {
        if ctx.tools.cancel.is_cancelled() {
            return Err(SuiteError::Cancelled);
        }
        #[expect(clippy::cast_precision_loss, reason = "item counts are far below 2^52")]
        (ctx.progress)(done as f64 / total as f64, Some(item.media.name.clone()));
        let outcome = match (&item.library, ctx.client) {
            (Some(linked), Some(client)) if item.due(true, now) == Some(Due::Library) => {
                let slug = match (&linked.op_project, &default_library) {
                    (Some(slug), _) | (None, Some(slug)) => slug.clone(),
                    (None, None) => default_library.insert(client.default_library().await?).clone(),
                };
                if !visible.contains_key(&slug) {
                    visible.insert(slug.clone(), client.visible_people(&slug).await?);
                }
                let read = read_item(client, &slug, linked, &visible[&slug], now).await;
                match read {
                    Ok(facts) => save(&ctx, linked, facts).await.map(|()| result.read += 1),
                    Err(error) => Err(error),
                }
            }
            _ => match measure::measure(&ctx.tools, ctx.project, &item.media.id).await {
                Ok(measured) => save_measured(&ctx, item, &measured).await.map(|()| result.measured += 1),
                Err(error) => Err(error),
            },
        };
        match outcome {
            Ok(()) => {}
            Err(error) if error.ends_a_pull() => return Err(error),
            Err(error) => {
                tracing::warn!(media = %item.media.id, %error, "a media item's facts were not read");
                result.failed += 1;
                last_error = Some(error);
            }
        }
    }
    let told = tell(&ctx, &mut result, &mut last_error).await?;
    match last_error {
        Some(error) if result.read + result.measured + told == 0 => Err(error),
        _ => Ok(result),
    }
}

/// Sends the engine the lines it does not have, or has an older form of, and says how many it took.
async fn tell<E: EngineReads>(
    ctx: &FactsContext<'_, E>,
    result: &mut FactsResult,
    last_error: &mut Option<SuiteError>,
) -> Result<usize, SuiteError> {
    let media = project_media(ctx.tools.engine, ctx.project).await?;
    let known = known(ctx.store, ctx.project, media).await?;
    let behind = known.iter().filter_map(|item| Some((&item.media.id, item.untold()?)));
    let mut told = 0;
    for (media, body) in behind.take(MAX_READ) {
        if ctx.tools.cancel.is_cancelled() {
            return Err(SuiteError::Cancelled);
        }
        let path = format!("/projects/{}/media/{media}/facts", ctx.project);
        match ctx.tools.engine.put(&path, &body).await {
            Ok(()) => told += 1,
            Err(error) if error.ends_a_pull() => return Err(error),
            Err(error) => {
                tracing::warn!(%media, %error, "the engine was not told what the library knows of a file");
                result.failed += 1;
                *last_error = Some(error);
            }
        }
    }
    Ok(told)
}

async fn save<E>(ctx: &FactsContext<'_, E>, linked: &LinkedFacts, facts: LibraryFacts) -> Result<(), SuiteError> {
    let (project, service) = (ctx.project.to_owned(), LIBRARY_SERVICE.to_owned());
    ctx.store.set_library_facts(project, service, linked.remote_id.clone(), facts).await.map_err(stored)
}

async fn save_measured<E>(ctx: &FactsContext<'_, E>, item: &Known, measured: &Measured) -> Result<(), SuiteError> {
    let measured = serde_json::to_value(measured).map_err(|e| SuiteError::Internal(e.to_string()))?;
    ctx.store.set_media_measured(ctx.project.to_owned(), item.media.id.clone(), &measured).await.map_err(stored)
}

/// What a library without this feature, or with nothing on this video, answers with; other failures stay failures.
fn or_nothing<T>(answer: Result<T, SuiteError>, nothing: T) -> Result<T, SuiteError> {
    match answer {
        Err(SuiteError::Upstream { status: 404 | 409 | 501, .. }) => Ok(nothing),
        answer => answer,
    }
}

/// What the library says about one pulled item now.
async fn read_item(
    client: &OpClient,
    slug: &str,
    linked: &LinkedFacts,
    visible: &BTreeSet<String>,
    now: i64,
) -> Result<LibraryFacts, SuiteError> {
    let id = &linked.remote_id;
    let detail = match client.detail(slug, id).await {
        // The library no longer has the item. What it said is kept, and it is not asked again at every look.
        Err(SuiteError::Upstream { status: 404, .. }) => {
            return Ok(LibraryFacts { read_at: Some(now), ..linked.facts.clone() });
        }
        detail => detail?,
    };
    let analysis = match detail.media_kind {
        MediaKind::Photo => None,
        MediaKind::Video => Some(read_video(client, slug, id).await?),
    };
    Ok(privacy::facts(detail, analysis.as_ref(), visible, now))
}

async fn read_video(client: &OpClient, slug: &str, id: &str) -> Result<VideoAnalysis, SuiteError> {
    let video = or_nothing(client.video(slug, id).await, VideoDetail::default())?;
    let people = or_nothing(client.video_people(slug, id).await, VideoPeople { people: Vec::new() })?;
    let tracks =
        if people.people.is_empty() { Vec::new() } else { or_nothing(client.face_tracks(slug, id).await, Vec::new())? };
    // What was said, else the subtitles that came with the video; the longest track of the kind.
    let rank = |source: &str| ["speech", "sidecar", "embedded"].iter().rev().position(|s| *s == source);
    let track = video.captions.iter().max_by_key(|t| (rank(&t.source), t.cue_count));
    let speech = match track {
        Some(track) => or_nothing(client.caption_text(slug, id, &track.caption_id).await, String::new())?,
        None => String::new(),
    };
    Ok(privacy::analysis(video, &people, &tracks, speech_lines(&speech)))
}

/// The cues of a `WebVTT` file as `OpenProcessor` writes it: a line with the times, then the words, then an empty line.
fn speech_lines(vtt: &str) -> Vec<SpeechLine> {
    let mut lines = Vec::new();
    let mut chars = 0;
    for block in vtt.replace("\r\n", "\n").split("\n\n") {
        let mut rows = block.lines().skip_while(|row| !row.contains("-->"));
        let Some((start, end)) = rows.next().and_then(|row| row.split_once("-->")) else { continue };
        let end = end.split_whitespace().next().unwrap_or_default();
        let (Some(start_s), Some(end_s)) = (clock(start.trim()), clock(end)) else { continue };
        let text = untagged(&rows.collect::<Vec<_>>().join(" "));
        chars += text.chars().count();
        if lines.len() == MAX_SPEECH_LINES || chars > MAX_SPEECH_CHARS {
            break;
        }
        if !text.is_empty() && end_s > start_s {
            lines.push(SpeechLine { start_s, end_s, text });
        }
    }
    lines
}

/// `01:02:03.450` or `02:03.450` in seconds.
fn clock(text: &str) -> Option<f64> {
    let parts: Vec<f64> = text.split(':').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    (parts.len() >= 2 && parts.iter().all(|p| p.is_finite() && *p >= 0.0))
        .then(|| parts.iter().fold(0.0, |seconds, part| seconds * 60.0 + part))
}

/// A cue's words without its tags, on one line.
fn untagged(text: &str) -> String {
    let mut words = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            c if !inside => words.push(c),
            _ => {}
        }
    }
    let words = words.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    crate::net::remote_text(&words, MAX_SPEECH_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_read_without_their_tags() {
        let vtt = "WEBVTT\r\n\r\nNOTE made by hand\n\n1\n00:00:01.000 --> 00:00:02.500 align:start\n<v Ana>Look &amp; \
                   <c.red>listen</c>\nnow\n\n01:00:00.000 --> 01:00:01.000\nLater\n\n00:05.000 --> 00:06.000\n\n\
                   xx --> 00:06.000\nBroken";
        let lines: Vec<_> = speech_lines(vtt).into_iter().map(|l| (l.start_s, l.end_s, l.text)).collect();
        assert_eq!(lines, [(1.0, 2.5, "Look & listen now".into()), (3600.0, 3601.0, "Later".into())]);
        let long = format!("WEBVTT\n\n{}", "00:01.000 --> 00:02.000\nword\n\n".repeat(MAX_SPEECH_LINES + 10));
        assert_eq!(speech_lines(&long).len(), MAX_SPEECH_LINES);
    }
}
