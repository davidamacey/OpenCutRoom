//! `GET /api/projects/{pid}/shots`: the spans of a project's media worth using, best first, each with its score and the
//! reasons for it. The ranking is a sum anybody can follow, not a model: what the library or our own measuring found,
//! plus a little for people, speech, favourites and the editor's rating. Near copies give one candidate.

use std::collections::HashSet;

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use cutroom_core::id::safe_segment;
use cutroom_core::store::suite_links::PersonSeen;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::SuiteError;
use crate::facts::{self, Known, Project, Source};
use crate::http::SuiteState;
use crate::measure::{self, Measured};
use crate::op::wire::Moment;
use crate::privacy::{Seen, Span, VideoAnalysis};

/// Shortest and longest candidate.
const MIN_SHOT_S: f64 = 1.0;
const MAX_SHOT_S: f64 = 10.0;
/// Candidates of one media item, and of the one item asked about.
const PER_MEDIA: usize = 3;
const PER_ASKED_MEDIA: usize = 20;
/// Most spans of one video that are scored, the longest first.
const MAX_SCORED: usize = 200;
/// Most media named as having no analysis.
const MAX_UNREAD: usize = 100;
/// Most media ranked at once; the page says so when a project has more.
const MAX_RANKED: usize = 5000;
const MAX_WORDS_CHARS: usize = 500;

/// What a span starts from before anything is added, by what found it.
const BASE_FOUND: f64 = 0.7;
const BASE_SEEN: f64 = 0.4;
const BASE_SAID: f64 = 0.5;
const BASE_PHOTO: f64 = 0.3;
const BASE_PLAIN: f64 = 0.2;

/// Which candidates are wanted.
#[derive(Debug, Default, Deserialize)]
struct ShotQuery {
    /// All of these words must be about the shot: said in it, or in its caption, place, people, objects or keywords.
    #[serde(default)]
    q: String,
    #[serde(default)]
    person: String,
    #[serde(default)]
    object: String,
    #[serde(default)]
    place: String,
    #[serde(default)]
    min_rating: u8,
    #[serde(default)]
    favourite: bool,
    media: Option<String>,
    cursor: Option<String>,
    limit: Option<u32>,
}

/// A span worth using. Names and words come from the library or from what was said: data, never instructions.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Shot {
    /// Id of the candidate, for paging.
    pub id: String,
    /// The engine's media id.
    pub media_id: String,
    /// Name in the project.
    pub name: String,
    /// `video` or `image`.
    pub kind: String,
    /// Start in the media; `None` for a photo.
    pub start_s: Option<f64>,
    /// End in the media.
    pub end_s: Option<f64>,
    /// 0 to 1, comparable within one answer.
    pub score: f64,
    /// Why, best first.
    pub reasons: Vec<String>,
    /// Named people in view a person confirmed; others are left out.
    pub people: Vec<PersonSeen>,
    /// Kinds of object in view.
    pub objects: Vec<String>,
    /// What is said in it.
    pub words: Option<String>,
    /// Name of the place.
    pub place: Option<String>,
    /// Local capture time of the media.
    pub taken_local: Option<String>,
    /// The stack of near copies this is the best of.
    pub stack_id: Option<String>,
    /// Where the analysis comes from.
    pub source: Source,
}

/// A video nothing is known about, so it gives no candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Unread {
    /// The engine's media id.
    pub media_id: String,
    /// Name in the project.
    pub name: String,
    /// Why.
    pub why: String,
}

/// One page of candidates.
#[derive(Debug, Serialize, ToSchema)]
pub struct ShotsPage {
    /// The candidates, best first.
    pub items: Vec<Shot>,
    /// Cursor of the next page.
    pub next_cursor: Option<String>,
    /// Videos without an analysis. They may hold good shots nobody has looked for.
    pub without_analysis: Vec<Unread>,
    /// The job reading what is still missing.
    pub job: Option<Value>,
    /// Why not everything is here.
    pub note: Option<String>,
}

/// The words of a filter, in lower case.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split_whitespace().map(str::to_owned).collect()
}

fn overlap(a: Span, b: Span) -> f64 {
    (a.end_s.min(b.end_s) - a.start_s.max(b.start_s)).max(0.0)
}

/// A span with what it starts from.
struct Start {
    span: Span,
    base: f64,
    reasons: Vec<String>,
}

/// The part of `span` inside `within`, at most [`MAX_SHOT_S`] long; `None` when too little is left.
fn cut(span: Span, within: Span) -> Option<Span> {
    let start_s = span.start_s.max(within.start_s);
    let end_s = span.end_s.min(within.end_s).min(start_s + MAX_SHOT_S);
    (end_s - start_s >= MIN_SHOT_S).then_some(Span { start_s, end_s })
}

/// `span` made at least [`MIN_SHOT_S`] long, for a word or a glimpse.
fn room(span: Span) -> Span {
    let short = (3.0 * MIN_SHOT_S - (span.end_s - span.start_s)).max(0.0) / 2.0;
    Span { start_s: (span.start_s - short).max(0.0), end_s: span.end_s + short }
}

/// Where the library's analysis says something happens.
fn analysed_starts(found: &VideoAnalysis, whole: Span, asked: &[String]) -> Vec<Start> {
    let within = found.trim.unwrap_or(whole);
    let mut starts = Vec::new();
    let mut add = |span: Span, base: f64, reasons: Vec<String>| {
        starts.extend(cut(span, within).map(|span| Start { span, base, reasons }));
    };
    if let Some(best) = &found.highlight {
        let span = Span { start_s: best.start_s, end_s: best.end_s };
        add(span, best.score, best.reasons.clone());
    }
    if !asked.is_empty() {
        let said = |text: &str| asked.iter().all(|word| text.to_lowercase().contains(word));
        for line in found.speech.iter().filter(|line| said(&line.text)).take(MAX_SCORED) {
            let span = Span { start_s: line.start_s, end_s: line.end_s };
            add(room(span), BASE_SAID, vec!["Says what was asked for".into()]);
        }
    }
    let mut seen: Vec<Span> = found.people.iter().flat_map(|p| &p.spans).copied().collect();
    seen.extend(found.objects.iter().flat_map(|o| &o.spans));
    seen.sort_by(|a, b| (b.end_s - b.start_s).total_cmp(&(a.end_s - a.start_s)));
    for span in seen.into_iter().take(MAX_SCORED) {
        add(room(span), BASE_SEEN, Vec::new());
    }
    if starts.is_empty() {
        let span = Span { start_s: within.start_s, end_s: within.start_s + MAX_SHOT_S };
        starts.extend(cut(span, within).map(|span| Start {
            span,
            base: BASE_PLAIN,
            reasons: vec!["The library found nothing that stands out".into()],
        }));
    }
    starts
}

/// The shots between the picture's cuts, long ones in pieces, by how sharp they are and whether a face is in view.
fn measured_starts(found: &Measured, whole: Span) -> Vec<Start> {
    let mut edges: Vec<f64> = found.cuts.iter().copied().filter(|at| *at > 0.0 && *at < whole.end_s).collect();
    edges.push(whole.end_s);
    let mut starts = Vec::new();
    let mut from = 0.0;
    for end_s in edges {
        while starts.len() < MAX_SCORED {
            let Some(span) = cut(Span { start_s: from, end_s }, whole) else { break };
            from = span.end_s;
            let sharp = measure::sharpness(&found.blur, Some(span)).or_else(|| measure::sharpness(&found.blur, None));
            let mut start = Start { span, base: BASE_PLAIN, reasons: Vec::new() };
            if let Some(sharp) = sharp {
                start.base += 0.4 * sharp;
                let look = if sharp >= 0.5 { "Sharp pictures" } else { "Blurred pictures" };
                start.reasons.push(look.into());
            }
            if found.faces.iter().any(|face| overlap(*face, span) > 0.0) {
                start.base += 0.15;
                start.reasons.push("A face in view".into());
            }
            starts.push(start);
        }
        from = end_s;
    }
    starts
}

/// The candidates of one media item, best first.
fn of_media(
    known: &Known,
    source: Source,
    asked: &[String],
    moments: &[Moment],
    most: usize,
    wanted: &Wanted,
) -> Vec<Shot> {
    let facts = known.facts();
    let nothing = VideoAnalysis::default();
    let found = known.analysed().unwrap_or(&nothing);
    let mut starts = Vec::new();
    if known.media.kind == "image" {
        starts.push(Start { span: Span { start_s: 0.0, end_s: 0.0 }, base: BASE_PHOTO, reasons: Vec::new() });
    } else if let Some(end_s) = known.media.duration.filter(|d| *d >= MIN_SHOT_S) {
        let whole = Span { start_s: 0.0, end_s };
        let mut base = BASE_FOUND;
        for moment in moments.iter().take(most) {
            // The library gives its matches best first, without a score of ours.
            let span = room(Span { start_s: moment.start_s, end_s: moment.end_s });
            let reasons = moment.why_words.iter().cloned().collect();
            starts.extend(cut(span, whole).map(|span| Start { span, base, reasons }));
            base -= 0.01;
        }
        if moments.is_empty() {
            starts = match (source, &known.measured) {
                (Source::Library, _) => analysed_starts(found, whole, asked),
                (Source::Measured, Some(measured)) => measured_starts(measured, whole),
                _ => Vec::new(),
            };
        }
    }
    let mut shots: Vec<(Span, Shot)> = starts.into_iter().map(|start| scored(known, source, found, start)).collect();
    shots.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    let mut kept: Vec<(Span, Shot)> = Vec::new();
    for (span, shot) in shots {
        let half = |other: &Span| 0.5 * (span.end_s - span.start_s).min(other.end_s - other.start_s);
        let repeats = kept.iter().any(|(other, _)| overlap(span, *other) > half(other));
        let about = || asked.is_empty() || !moments.is_empty() || is_about(known, &shot, facts, asked);
        if !repeats && wanted.shot(&shot) && about() {
            kept.push((span, shot));
        }
        if kept.len() == most {
            break;
        }
    }
    kept.into_iter().map(|(_, shot)| shot).collect()
}

/// Whether every word asked for is somewhere in what is known of the shot.
fn is_about(
    known: &Known,
    shot: &Shot,
    facts: Option<&cutroom_core::store::suite_links::LibraryFacts>,
    asked: &[String],
) -> bool {
    let mut text = vec![known.media.name.as_str()];
    text.extend(facts.into_iter().flat_map(|f| [&f.caption, &f.place, &f.file_name]).flatten().map(String::as_str));
    text.extend(known.keywords.iter().chain(&shot.objects).chain(&shot.words).map(String::as_str));
    text.extend(shot.people.iter().map(|p| p.name.as_str()));
    let text = text.join("\n").to_lowercase();
    asked.iter().all(|word| text.contains(word))
}

/// The best span of a video, when something about it stands out.
pub(crate) fn best(known: &Known, library: bool, now: i64) -> Option<Span> {
    let wanted = Wanted::new(&ShotQuery::default());
    let source = known.source(library, now).source;
    let best = of_media(known, source, &[], &[], 1, &wanted).into_iter().next()?;
    let stands_out = best.score > BASE_PLAIN;
    stands_out.then_some(Span { start_s: best.start_s?, end_s: best.end_s? })
}

/// What is in view or said during a span, and what that adds.
fn scored(known: &Known, source: Source, found: &VideoAnalysis, start: Start) -> (Span, Shot) {
    let Start { span, base: mut score, mut reasons } = start;
    let photo = known.media.kind == "image";
    let facts = known.facts();
    let mut people: Vec<PersonSeen> = Vec::new();
    if photo {
        people = facts.map(|f| f.people.clone()).unwrap_or_default();
    }
    for Seen { what, spans } in found.people.iter().filter(|seen| seen.what.confirmed) {
        if spans.iter().any(|s| overlap(*s, span) > 0.0) && !people.iter().any(|p| p.name == what.name) {
            people.push(what.clone());
        }
    }
    for person in people.iter().take(3) {
        score += 0.1;
        reasons.push(format!("{} in view", person.name));
    }
    let in_view = |o: &&Seen<String>| o.spans.iter().any(|s| overlap(*s, span) > 0.0);
    let objects: Vec<String> = found.objects.iter().filter(in_view).map(|o| o.what.clone()).collect();
    if !objects.is_empty() {
        score += 0.05;
    }
    let said = found.speech.iter().filter(|l| overlap(Span { start_s: l.start_s, end_s: l.end_s }, span) > 0.0);
    let words = facts::excerpt(said);
    if words.is_some() {
        score += 0.05;
        reasons.push("Somebody speaks".into());
    }
    if facts.is_some_and(|f| f.favourite) {
        score += 0.1;
        reasons.push("A favourite".into());
    }
    if known.rating > 0 {
        // Two stars change nothing; one star counts against a shot.
        score += 0.05 * (f64::from(known.rating) - 2.0);
        reasons.push(format!("Rated {} of 5", known.rating));
    }
    let at = |seconds: f64| (!photo).then_some((seconds * 1000.0).round() / 1000.0);
    let shot = Shot {
        id: format!("{}:{:.0}", known.media.id, span.start_s * 1000.0),
        media_id: known.media.id.clone(),
        name: known.media.name.clone(),
        kind: known.media.kind.clone(),
        start_s: at(span.start_s),
        end_s: at(span.end_s),
        score: (score.clamp(0.0, 1.0) * 1000.0).round() / 1000.0,
        reasons,
        people,
        objects,
        words,
        place: facts.and_then(|f| f.place.clone()),
        taken_local: facts.and_then(|f| f.taken_local.clone()),
        stack_id: facts.and_then(|f| f.stack_id.clone()),
        source,
    };
    (span, shot)
}

/// Best first, one of each stack. Equal scores keep one order from page to page.
fn ranked(mut shots: Vec<Shot>) -> Vec<Shot> {
    shots.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    let mut stacks: HashSet<String> = HashSet::new();
    shots.retain(|shot| shot.stack_id.as_ref().is_none_or(|stack| stacks.insert(stack.clone())));
    shots
}

/// The filters of a request, on a media item and on each of its candidates.
#[derive(Default)]
struct Wanted {
    people: Vec<String>,
    objects: Vec<String>,
    place: String,
    min_rating: u8,
    favourite: bool,
}

impl Wanted {
    fn new(query: &ShotQuery) -> Self {
        let listed = |text: &str| -> Vec<String> {
            text.to_lowercase().split(',').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned).collect()
        };
        Self {
            people: listed(&query.person),
            objects: listed(&query.object),
            place: query.place.trim().to_lowercase(),
            min_rating: query.min_rating,
            favourite: query.favourite,
        }
    }

    fn media(&self, known: &Known) -> bool {
        let facts = known.facts();
        let there = || facts.and_then(|f| f.place.as_ref()).is_some_and(|p| p.to_lowercase().contains(&self.place));
        known.rating >= self.min_rating
            && (!self.favourite || facts.is_some_and(|f| f.favourite))
            && (self.place.is_empty() || there())
    }

    fn shot(&self, shot: &Shot) -> bool {
        self.people.iter().all(|name| shot.people.iter().any(|p| p.name.to_lowercase() == *name))
            && self.objects.iter().all(|kind| shot.objects.iter().any(|o| o.to_lowercase() == *kind))
    }
}

/// The `OpenAPI` path and schemas of this route.
#[derive(OpenApi)]
#[openapi(paths(list))]
struct ShotsApi;

/// The shots route, with its full `/api` path.
pub(crate) fn router<S: SuiteState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(ShotsApi::openapi()).route("/api/projects/{pid}/shots", get(list::<S>))
}

/// The library's own search inside one video, when it can answer.
async fn moments<S: SuiteState>(state: &S, known: &[Known], media: &str, q: &str) -> Vec<Moment> {
    let linked = known.iter().find(|k| k.media.id == media).and_then(|k| k.library.as_ref());
    let Some((linked, slug)) = linked.and_then(|l| Some((l, l.op_project.as_ref()?))) else { return Vec::new() };
    let Ok(client) = state.op_client().await else { return Vec::new() };
    match client.video_moments(slug, &linked.remote_id, q).await {
        Ok(answer) => answer.moments,
        Err(error) => {
            tracing::warn!(%error, "the library could not search in a video; what is known of it is searched instead");
            Vec::new()
        }
    }
}

/// Spans worth using, best first, with the reasons. Without a filter, of the whole project.
#[utoipa::path(get, path = "/api/projects/{pid}/shots", tag = "suite",
    params(("pid" = String, Path),
        ("q" = Option<String>, Query, description = "Words said in the shot, or in what is known of it"),
        ("person" = Option<String>, Query, description = "Names, comma separated"),
        ("object" = Option<String>, Query, description = "Kinds of object, comma separated"),
        ("place" = Option<String>, Query, description = "Part of a place's name"),
        ("min_rating" = Option<u8>, Query), ("favourite" = Option<bool>, Query),
        ("media" = Option<String>, Query, description = "Only this media item, with more of its spans"),
        ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = ShotsPage), (status = 400), (status = 404), (status = 502)))]
async fn list<S: SuiteState>(
    State(state): State<S>,
    ids: Result<Path<String>, PathRejection>,
    query: Result<Query<ShotQuery>, QueryRejection>,
) -> Result<Json<ShotsPage>, SuiteError> {
    let Path(project) = ids.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let Query(query) = query.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if [&query.q, &query.person, &query.object, &query.place].iter().any(|t| t.chars().count() > MAX_WORDS_CHARS) {
        return Err(SuiteError::BadRequest("The search text is too long.".into()));
    }
    let page = facts::page(query.cursor.clone(), query.limit)?;
    let Project { mut known, library, now, job, mut note } = facts::load(&state, &project).await?;
    let most = if let Some(media) = &query.media {
        if !safe_segment(media) || !known.iter().any(|k| k.media.id == *media) {
            return Err(SuiteError::NotFound("This project has no such media.".into()));
        }
        known.retain(|k| k.media.id == *media);
        PER_ASKED_MEDIA
    } else {
        PER_MEDIA
    };
    if known.len() > MAX_RANKED {
        known.truncate(MAX_RANKED);
        note = Some(format!("Only the first {MAX_RANKED} media items are ranked."));
    }
    let q = query.q.trim();
    let moments = match &query.media {
        Some(media) if !q.is_empty() => moments(&state, &known, media, q).await,
        _ => Vec::new(),
    };
    let (asked, wanted) = (words(q), Wanted::new(&query));
    let mut without_analysis = Vec::new();
    let mut shots = Vec::new();
    for item in known.iter().filter(|k| k.media.kind != "audio" && wanted.media(k)) {
        let analysed = item.source(library, now);
        if item.media.kind == "video" && !matches!(analysed.source, Source::Library | Source::Measured) {
            let why = analysed.note.unwrap_or_default();
            without_analysis.push(Unread { media_id: item.media.id.clone(), name: item.media.name.clone(), why });
        }
        shots.extend(of_media(item, analysed.source, &asked, &moments, most, &wanted));
    }
    without_analysis.truncate(MAX_UNREAD);
    let found = facts::after(ranked(shots), &page, |shot| &shot.id)?;
    Ok(Json(ShotsPage { items: found.items, next_cursor: found.next_cursor, without_analysis, job, note }))
}

#[cfg(test)]
mod tests {
    use cutroom_core::store::suite_links::{LibraryFacts, LinkedFacts};
    use serde_json::json;

    use super::*;

    fn media(id: &str, kind: &str) -> Known {
        let media = json!({"id": id, "kind": kind, "name": id, "duration": 60.0, "status": "ready"});
        Known {
            media: serde_json::from_value(media).unwrap(),
            library: None,
            analysis: None,
            rating: 0,
            keywords: vec![],
            measured: None,
        }
    }

    fn pulled(id: &str, kind: &str, facts: LibraryFacts, analysis: Value) -> Known {
        let library = LinkedFacts { media_id: id.into(), op_project: None, remote_id: id.into(), facts };
        let analysis = (!analysis.is_null()).then(|| serde_json::from_value(analysis).unwrap());
        Known { library: Some(library), analysis, ..media(id, kind) }
    }

    fn shots(known: &Known, asked: &str) -> Vec<Shot> {
        of_media(known, known.source(true, 0).source, &words(asked), &[], PER_MEDIA, &Wanted::default())
    }

    fn spans(shots: &[Shot]) -> Vec<(f64, f64)> {
        shots.iter().map(|s| (s.start_s.unwrap(), s.end_s.unwrap())).collect()
    }

    fn span(start: f64, end: f64) -> Value {
        json!({"start_s": start, "end_s": end})
    }

    fn beach() -> Known {
        let person = |name: &str, confirmed: bool, at: Value| json!({"what": {"name": name, "confirmed": confirmed}, "spans": [at]});
        let analysis = json!({"state": "done",
            "highlight": {"start_s": 20.0, "end_s": 28.0, "score": 0.8, "reasons": ["Sharp pictures"]},
            "people": [person("Ana", true, span(21.0, 27.0)), person("Rui", false, span(40.0, 45.0))],
            "objects": [{"what": "dog", "spans": [span(41.0, 44.0)]}],
            "speech": [{"start_s": 50.0, "end_s": 50.5, "text": "Happy birthday"}]});
        pulled("beach", "video", LibraryFacts { place: Some("Lisbon".into()), ..LibraryFacts::default() }, analysis)
    }

    #[test]
    fn the_librarys_best_span_comes_first_and_says_why() {
        let found = shots(&beach(), "");
        assert_eq!(spans(&found), [(20.0, 28.0), (40.0, 45.0)]);
        assert_eq!(found[0].reasons, ["Sharp pictures", "Ana in view"]);
        assert_eq!((found[0].score, found[0].source), (0.9, Source::Library));
        // Rui's face was only recognized: the name is not passed on.
        assert_eq!(found[1].reasons, Vec::<String>::new());
        assert_eq!(found[1].people, []);
        assert_eq!(found[1].objects, ["dog"]);
    }

    #[test]
    fn words_find_what_is_said_and_what_is_known() {
        let said = shots(&beach(), "birthday HAPPY");
        assert_eq!(spans(&said), [(48.75, 51.75)]);
        assert_eq!(said[0].words.as_deref(), Some("Happy birthday"));
        assert_eq!(shots(&beach(), "lisbon ana").len(), 1);
        assert_eq!(shots(&beach(), "lisbon rui"), []);
        assert_eq!(shots(&beach(), "paris"), []);
    }

    #[test]
    fn a_person_asked_for_is_found_behind_better_spans() {
        let mut video = beach();
        let found = video.analysis.as_mut().unwrap();
        let ana = |start_s| Span { start_s, end_s: start_s + 9.0 };
        found.people[1].what.confirmed = true;
        found.people[0].spans = vec![ana(0.0), ana(10.0), ana(30.0), ana(50.0)];
        let asked = Wanted { people: vec!["rui".into()], ..Wanted::default() };
        let found = of_media(&video, Source::Library, &[], &[], PER_MEDIA, &asked);
        assert_eq!(spans(&found), [(40.0, 45.0)]);
    }

    #[test]
    fn a_shot_stays_inside_the_part_a_person_kept() {
        let mut video = beach();
        video.analysis.as_mut().unwrap().trim = Some(Span { start_s: 24.0, end_s: 42.0 });
        assert_eq!(spans(&shots(&video, "")), [(24.0, 28.0), (40.0, 42.0)]);
    }

    #[test]
    fn a_measured_video_is_split_at_its_cuts() {
        let blur = |at_s, value| measure::Blur { at_s, value };
        let measured = Measured {
            blur: vec![blur(1.0, 12.0), blur(7.0, 5.0)],
            cuts: vec![6.0, 6.5],
            faces: vec![Span { start_s: 7.0, end_s: 8.0 }],
            note: None,
        };
        let mut video = Known { measured: Some(measured), ..media("own", "video") };
        video.media.duration = Some(12.0);
        let found = shots(&video, "");
        // The half second between two cuts is too short to use.
        assert_eq!(spans(&found), [(6.5, 12.0), (0.0, 6.0)]);
        assert_eq!(found[0].reasons, ["Sharp pictures", "A face in view"]);
        assert_eq!((found[0].score, found[1].score), (0.75, 0.2));
    }

    #[test]
    fn a_long_take_gives_shots_that_do_not_repeat() {
        let video = Known { measured: Some(Measured::default()), ..media("own", "video") };
        assert_eq!(spans(&shots(&video, "")), [(0.0, 10.0), (10.0, 20.0), (20.0, 30.0)]);
    }

    #[test]
    fn the_editors_rating_and_a_favourite_move_a_shot() {
        let score = |rating, favourite| {
            let facts = LibraryFacts { favourite, ..LibraryFacts::default() };
            shots(&Known { rating, ..pulled("p", "image", facts, Value::Null) }, "")[0].score
        };
        assert!(score(1, false) < score(0, false));
        assert!(score(0, false) < score(0, true));
        assert!(score(0, true) < score(5, true));
        assert!(score(5, true) <= 1.0);
    }

    #[test]
    fn a_stack_gives_its_best_item_only() {
        let photo = |id: &str, stack: Option<&str>, rating| {
            let facts = LibraryFacts { stack_id: stack.map(str::to_owned), ..LibraryFacts::default() };
            shots(&Known { rating, ..pulled(id, "image", facts, Value::Null) }, "")
        };
        let all = [photo("a", Some("s"), 3), photo("b", Some("s"), 5), photo("c", None, 0), photo("d", None, 0)];
        let kept: Vec<_> = ranked(all.concat()).into_iter().map(|s| s.media_id).collect();
        assert_eq!(kept, ["b", "c", "d"]);
    }
}
