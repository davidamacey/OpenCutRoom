//! What cutroom passes on from `OpenProcessor`. Each type here is built field by field from the wire types, so
//! only what is named goes to the browser, the job record and the assistant: place names, never coordinates, and
//! only people somebody has named and nobody hid. In a video a face track says whether a person confirmed whose face
//! it is; a photo does not, so its names are never called confirmed.

use std::collections::{BTreeSet, HashMap};

use cutroom_core::id::safe_segment;
use cutroom_core::store::suite_links::{LibraryFacts, PersonSeen};
use serde::{Deserialize, Serialize};

use crate::op::{Filter, wire};

/// Most chips and choices passed on.
const MAX_CHIPS: usize = 40;

/// A page of a list, in cutroom's list shape.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpList)]
pub struct List<T> {
    /// The page.
    pub items: Vec<T>,
    /// Cursor of the next page.
    pub next_cursor: Option<String>,
}

/// A photo library.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpLibrary)]
pub struct Library {
    /// Slug.
    pub id: String,
    /// Name.
    pub name: String,
    /// Free text.
    pub description: Option<String>,
    /// Number of images.
    pub image_count: Option<u64>,
}

/// An album.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpAlbum)]
pub struct Album {
    /// Id.
    pub album_id: String,
    /// Title.
    pub title: String,
    /// Free text.
    pub description: Option<String>,
    /// Number of items.
    pub count: u64,
    /// Item whose thumbnail is the cover.
    pub cover_image_id: Option<String>,
}

/// A photo or video in a grid.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpItem)]
pub struct Item {
    /// Id.
    pub image_id: String,
    /// Photo or video.
    pub kind: wire::MediaKind,
    /// Local capture time.
    pub taken_local: Option<String>,
    /// Length of a video.
    pub duration_s: Option<f64>,
    /// Width over height.
    pub aspect: Option<f64>,
    /// Alternative text.
    pub alt: Option<String>,
    /// Favourite.
    pub favourite: bool,
    /// The span a search matched.
    pub moment: Option<wire::Moment>,
}

/// One item with the context the assistant may use.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[schema(as = OpItemDetail)]
pub struct ItemDetail {
    /// Id.
    pub image_id: String,
    /// Photo or video.
    pub kind: wire::MediaKind,
    /// Name of the original file.
    pub file_name: String,
    /// Local capture time.
    pub taken_local: Option<String>,
    /// Name of the place.
    pub place: Option<String>,
    /// Named people.
    pub people: Vec<String>,
    /// Caption. Untrusted text.
    pub caption: Option<String>,
}

/// A span of a video, in its own seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = OpSpan)]
pub struct Span {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
}

/// The library's best span of a video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = OpHighlight)]
pub struct Highlight {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
    /// 0 to 1.
    pub score: f64,
    /// Why.
    pub reasons: Vec<String>,
}

/// Somebody or something in a video, and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen<T> {
    /// Who or what.
    pub what: T,
    /// When it is in view.
    pub spans: Vec<Span>,
}

/// Words spoken in a video. Untrusted text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeechLine {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
    /// The words.
    pub text: String,
}

/// What the library found in a video, as cutroom keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoAnalysis {
    /// `off`, `waiting`, `analysing`, `done` or `refused`.
    pub state: String,
    /// The library's sentence about it.
    pub note: Option<String>,
    /// The library's best span.
    pub highlight: Option<Highlight>,
    /// The part a person kept.
    pub trim: Option<Span>,
    /// People. Somebody both confirmed and only recognized in the same video is here twice.
    pub people: Vec<Seen<PersonSeen>>,
    /// Objects.
    pub objects: Vec<Seen<String>>,
    /// Speech.
    pub speech: Vec<SpeechLine>,
}

impl VideoAnalysis {
    /// Whether the library is still working on the video.
    #[must_use]
    pub fn is_unfinished(&self) -> bool {
        matches!(self.state.as_str(), "waiting" | "analysing")
    }

    /// Everybody in the video once, confirmed where any of their faces is.
    #[must_use]
    pub fn everybody(&self) -> Vec<PersonSeen> {
        let mut all: Vec<PersonSeen> = Vec::new();
        for Seen { what: person, .. } in &self.people {
            match all.iter_mut().find(|p| p.name == person.name) {
                Some(known) => known.confirmed |= person.confirmed,
                None => all.push(person.clone()),
            }
        }
        all
    }
}

/// A sentence read as search terms.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpUnderstood)]
pub struct Understood {
    /// The words left to search with.
    pub q: String,
    /// The terms, as `GET /api/op/moments` takes them.
    pub filter: Filter,
    /// What each part was read as.
    pub chips: Vec<Chip>,
    /// Words the library read as terms cutroom does not pass on. They are back in `q`.
    pub left_out: Vec<String>,
    /// The library is not sure of its reading.
    pub unsure: bool,
}

/// One part of a sentence.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpChip)]
pub struct Chip {
    /// Id, for `drop`, `pick` and `apply`.
    pub chip_id: String,
    /// `person`, `place`, `date` and others.
    pub kind: String,
    /// What it was read as.
    pub label: String,
    /// The words it was read from.
    pub typed: String,
    /// Its terms are in the filter. An offered chip only ranks through `q` until it is applied.
    pub applied: bool,
    /// Other readings.
    pub alternatives: Vec<ChipChoice>,
}

/// Another reading of a part of a sentence.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpChipChoice)]
pub struct ChipChoice {
    /// Id, for `pick`.
    pub chip_id: String,
    /// What it is.
    pub label: String,
}

/// A named person.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpPerson)]
pub struct Person {
    /// Id, for filtering a search.
    pub person_id: String,
    /// Name.
    pub name: String,
    /// Number of photos.
    pub photo_count: u64,
}

/// A memory.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = OpMemory)]
pub struct Memory {
    /// Id.
    pub memory_id: String,
    /// Title.
    pub title: String,
    /// Second line.
    pub subtitle: Option<String>,
    /// Number of photos.
    pub photo_count: u64,
    /// Item whose thumbnail is the cover.
    pub cover_image_id: Option<String>,
}

fn filled(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// The item id inside a `…/{image_id}/thumbnail?…` address.
fn cover_id(url: Option<&str>) -> Option<String> {
    let path = url?.split('?').next()?;
    let id = path.strip_suffix("/thumbnail")?.rsplit('/').next()?;
    safe_segment(id).then(|| id.to_owned())
}

/// Only the libraries of a project list, the server's default first.
#[must_use]
pub fn libraries(mut answer: wire::Projects) -> List<Library> {
    let default = answer.default_slug.take();
    answer.projects.sort_by_key(|p| Some(&p.slug) != default.as_ref());
    let items = answer
        .projects
        .into_iter()
        .filter(|p| p.kind == "library" && p.status == "active")
        .map(|p| Library {
            id: p.slug,
            name: p.display_name,
            description: filled(p.description),
            image_count: p.counts.and_then(|c| c.images),
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

/// Albums.
#[must_use]
pub fn albums(answer: wire::Albums) -> List<Album> {
    let items = answer
        .albums
        .into_iter()
        .map(|a| Album {
            cover_image_id: cover_id(a.cover_url.as_deref()),
            album_id: a.album_id,
            title: a.title,
            description: filled(a.description),
            count: a.member_count,
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

/// Grid tiles.
#[must_use]
pub fn tiles(answer: wire::Tiles) -> List<Item> {
    let items = answer
        .photos
        .into_iter()
        .map(|t| Item {
            image_id: t.image_id,
            kind: t.media_kind,
            taken_local: t.taken_local,
            duration_s: t.duration_s,
            aspect: t.aspect,
            alt: filled(t.alt),
            favourite: t.favourite,
            moment: t.moment,
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

/// The video list in the shape of a grid.
#[must_use]
pub fn videos(answer: wire::Videos) -> List<Item> {
    let items = answer
        .videos
        .into_iter()
        .map(|v| Item {
            image_id: v.image_id,
            kind: wire::MediaKind::Video,
            taken_local: v.taken_local,
            duration_s: v.duration_s,
            aspect: None,
            alt: Some(v.file_name),
            favourite: false,
            moment: None,
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

/// One item: the place label and the people in `visible` ([`crate::OpClient::visible_people`]), nothing else about
/// where or who.
#[must_use]
pub fn detail(answer: wire::Detail, visible: &BTreeSet<String>) -> ItemDetail {
    ItemDetail {
        image_id: answer.image_id,
        kind: answer.media_kind,
        file_name: answer.file_name,
        taken_local: answer.capture.and_then(|c| c.taken_local),
        place: filled(answer.place.and_then(|p| p.label)),
        people: named(answer.people, visible),
        caption: filled(answer.caption),
    }
}

fn named(people: Vec<wire::PhotoPerson>, visible: &BTreeSet<String>) -> Vec<String> {
    let shown = |p: &wire::PhotoPerson| p.person_id.as_ref().is_some_and(|id| visible.contains(id));
    people.into_iter().filter(shown).filter_map(|p| filled(p.name)).collect()
}

/// One item as cutroom keeps it, read at `now`. A video's people come from its analysis, which knows who is confirmed.
#[must_use]
pub fn facts(
    mut answer: wire::Detail,
    analysis: Option<&VideoAnalysis>,
    visible: &BTreeSet<String>,
    now: i64,
) -> LibraryFacts {
    let favourite = answer.annotations.take().is_some_and(|a| a.favourite);
    let stack_id = answer.near_dup_group_id.take();
    let item = detail(answer, visible);
    let mut people = analysis.map(VideoAnalysis::everybody).unwrap_or_default();
    for name in item.people {
        if !people.iter().any(|p| p.name == name) {
            people.push(PersonSeen { name, confirmed: false });
        }
    }
    LibraryFacts {
        file_name: filled(Some(item.file_name)),
        caption: item.caption,
        people,
        place: item.place,
        taken_local: item.taken_local,
        favourite,
        stack_id,
        analysis: analysis.and_then(|a| serde_json::to_value(a).ok()),
        read_at: Some(now),
    }
}

fn span(s: wire::Span) -> Option<Span> {
    (s.start_s.is_finite() && s.end_s.is_finite() && s.start_s >= 0.0 && s.end_s > s.start_s)
        .then_some(Span { start_s: s.start_s, end_s: s.end_s })
}

/// What the library found in a video. A person is confirmed only where a face track of theirs is.
#[must_use]
pub fn analysis(
    video: wire::VideoDetail,
    people: &wire::VideoPeople,
    tracks: &[wire::FaceTrack],
    speech: Vec<SpeechLine>,
) -> VideoAnalysis {
    let mut followed: HashMap<(&str, bool), Vec<Span>> = HashMap::new();
    for track in tracks {
        let confirmed = match track.state.as_deref() {
            Some("confirmed") => true,
            Some("assigned") => false,
            _ => continue,
        };
        if let (Some(person), Some(span)) =
            (track.person_id.as_deref(), span(wire::Span { start_s: track.start_s, end_s: track.end_s }))
        {
            followed.entry((person, confirmed)).or_default().push(span);
        }
    }
    let mut seen = Vec::new();
    for person in &people.people {
        let Some(name) = filled(person.name.clone()) else { continue };
        let before = seen.len();
        for confirmed in [true, false] {
            if let Some(spans) = followed.remove(&(person.person_id.as_str(), confirmed)) {
                seen.push(Seen { what: PersonSeen { name: name.clone(), confirmed }, spans });
            }
        }
        if seen.len() == before {
            let spans = person.spans.iter().copied().filter_map(span).collect();
            seen.push(Seen { what: PersonSeen { name, confirmed: false }, spans });
        }
    }
    let stage = video.analysis;
    VideoAnalysis {
        note: stage.as_ref().and_then(|s| filled(s.words.clone())),
        state: stage.map_or_else(|| "off".to_owned(), |s| s.state),
        highlight: video.highlight.and_then(|h| {
            let Span { start_s, end_s } = span(wire::Span { start_s: h.start_s, end_s: h.end_s })?;
            Some(Highlight { start_s, end_s, score: h.score.clamp(0.0, 1.0), reasons: h.reasons })
        }),
        trim: video.trim.and_then(span),
        people: seen,
        objects: video
            .objects
            .into_iter()
            .map(|o| Seen { what: o.class_name, spans: o.spans.into_iter().filter_map(span).collect() })
            .collect(),
        speech,
    }
}

/// Whether a person chip's id (`person:<id>`, or several with commas) names visible people only.
fn names_visible(chip_id: &str, visible: &BTreeSet<String>) -> bool {
    chip_id.strip_prefix("person:").is_some_and(|ids| ids.split(',').all(|id| visible.contains(id)))
}

/// Whether cutroom passes on what a chip says: its terms, and nobody who is hidden.
#[must_use]
pub fn carries(chip: &wire::Chip, visible: &BTreeSet<String>) -> bool {
    Filter::from_terms(&chip.filter).is_some() && (chip.kind != "person" || names_visible(&chip.chip_id, visible))
}

/// A sentence read as search terms. The caller has had the applied chips that [`carries`] refuses dropped.
#[must_use]
pub fn understood(answer: wire::Understood, left_out: Vec<String>, visible: &BTreeSet<String>) -> Understood {
    let chips = answer.chips.into_iter().filter(|chip| carries(chip, visible)).take(MAX_CHIPS);
    let chips = chips.map(|chip| {
        let person = chip.kind == "person";
        let shown = |c: &wire::ChipChoice| !person || names_visible(&c.chip_id, visible);
        let choice = |c: wire::ChipChoice| ChipChoice { chip_id: c.chip_id, label: c.label };
        Chip {
            alternatives: chip.alternatives.into_iter().filter(shown).take(MAX_CHIPS).map(choice).collect(),
            chip_id: chip.chip_id,
            kind: chip.kind,
            label: chip.label,
            typed: chip.typed,
            applied: chip.applied,
        }
    });
    Understood {
        chips: chips.collect(),
        q: answer.query.unwrap_or_default(),
        filter: Filter::from_terms(&answer.filter).unwrap_or_default(),
        left_out,
        unsure: answer.unsure,
    }
}

/// Named, visible people.
#[must_use]
pub fn people(answer: wire::People) -> List<Person> {
    let items = answer
        .people
        .into_iter()
        .filter(|p| !p.hidden)
        .filter_map(|p| {
            let name = filled(p.name)?;
            Some(Person { person_id: p.person_id, name, photo_count: p.photo_count })
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

/// Memories.
#[must_use]
pub fn memories(answer: wire::Memories) -> List<Memory> {
    let items = answer
        .memories
        .into_iter()
        .map(|m| Memory {
            cover_image_id: cover_id(m.cover_url.as_deref()),
            memory_id: m.memory_id,
            title: m.title,
            subtitle: filled(m.subtitle),
            photo_count: m.photo_count,
        })
        .collect();
    List { items, next_cursor: answer.next_cursor }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn detail_keeps_the_place_name_and_named_people_only() {
        let wire: wire::Detail = serde_json::from_value(json!({
            "image_id": "abc", "media_kind": "photo", "file_name": "IMG_0042.JPG",
            "capture": {"taken_local": "2026-06-10T14:32:00", "has_location": true,
                        "location": {"lat": 38.7223, "lon": -9.1393}},
            "place": {"label": "Lisbon, Portugal", "point": {"key": "p", "name": "38.7223,-9.1393"}},
            "people": [{"person_id": "1", "name": "Ana"}, {"person_id": "2", "name": null},
                       {"person_id": "3", "name": "  "}, {"person_id": "4", "name": "Hidden"}, {"name": "Nobody"}],
            "annotations": {"hidden": false}
        }))
        .unwrap();
        let visible = ["1", "2", "3"].map(str::to_owned).into();
        let out = serde_json::to_string(&detail(wire, &visible)).unwrap();
        assert!(out.contains("Lisbon, Portugal"), "{out}");
        assert!(out.contains(r#""people":["Ana"]"#), "{out}");
        for secret in ["38.7223", "9.1393", "location", "point", "person_id", "Hidden", "Nobody"] {
            assert!(!out.contains(secret), "{secret} in {out}");
        }
    }

    #[test]
    fn people_without_a_name_or_hidden_are_dropped() {
        let wire: wire::People = serde_json::from_value(json!({"people": [
            {"person_id": "1", "name": "Ana", "photo_count": 4},
            {"person_id": "2", "name": null, "photo_count": 90},
            {"person_id": "3", "name": "Rui", "hidden": true}
        ], "next_cursor": "c2"}))
        .unwrap();
        let list = people(wire);
        assert_eq!(list.items.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Ana"]);
        assert_eq!(list.next_cursor.as_deref(), Some("c2"));
    }

    #[test]
    fn a_person_is_confirmed_only_where_a_face_track_is() {
        let people = json!({"people": [
            {"person_id": "ana", "name": "Ana", "spans": [{"start_s": 1.0, "end_s": 9.0}]},
            {"person_id": "rui", "name": "Rui", "spans": [{"start_s": 2.0, "end_s": 3.0}]},
            {"person_id": "eva", "name": "Eva", "spans": [{"start_s": 4.0, "end_s": 5.0}]},
            {"person_id": "x", "name": null, "spans": []}]});
        let track = |person: Option<&str>, state: &str, start: f64| json!({"track_no": 1, "person_id": person, "state": state, "start_s": start, "end_s": start + 1.0});
        let tracks: Vec<wire::FaceTrack> = serde_json::from_value(json!([
            track(Some("ana"), "confirmed", 1.0),
            track(Some("ana"), "assigned", 8.0),
            track(Some("rui"), "assigned", 2.0),
            // The library names nobody on a suggested face; if it did, it would still not be them.
            track(Some("eva"), "suggested", 4.0),
            track(Some("x"), "confirmed", 6.0),
            track(None, "unassigned", 7.0)
        ]))
        .unwrap();
        let found =
            analysis(wire::VideoDetail::default(), &serde_json::from_value(people).unwrap(), &tracks, Vec::new());
        let seen: Vec<_> =
            found.people.iter().map(|p| (p.what.name.as_str(), p.what.confirmed, p.spans[0].start_s)).collect();
        assert_eq!(seen, [("Ana", true, 1.0), ("Ana", false, 8.0), ("Rui", false, 2.0), ("Eva", false, 4.0)]);
        let everybody: Vec<_> = found.everybody().into_iter().map(|p| (p.name, p.confirmed)).collect();
        assert_eq!(everybody, [("Ana".into(), true), ("Rui".into(), false), ("Eva".into(), false)]);
    }

    #[test]
    fn a_sentence_passes_on_no_map_area_and_nobody_hidden() {
        let answer: wire::Understood = serde_json::from_value(json!({
            "sentence": "s", "query": "beach", "language": "en", "filter": {"place": ["country:IT"]},
            "chips": [
                {"chip_id": "place:country:IT", "kind": "place", "label": "Italy", "applied": true,
                 "filter": {"place": ["country:IT"]}},
                {"chip_id": "person:1", "kind": "person", "label": "Ana", "applied": false, "filter": {"person": ["1"]},
                 "alternatives": [{"chip_id": "person:1", "label": "Ana B"}, {"chip_id": "person:9", "label": "Ana H"}]},
                {"chip_id": "person:9", "kind": "person", "label": "Ana H", "filter": {"person": ["9"]}},
                {"chip_id": "area", "kind": "place", "label": "38.72", "filter": {"geo_bbox": [1.0, 2.0, 3.0, 4.0]}}]
        }))
        .unwrap();
        let said = understood(answer, vec![], &["1".to_owned()].into());
        let chips: Vec<_> = said.chips.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(chips, ["Italy", "Ana"]);
        assert_eq!(said.chips[1].alternatives.len(), 1);
        assert_eq!((said.filter.place, said.q.as_str()), (vec!["country:IT".to_owned()], "beach"));
    }

    #[test]
    fn cover_id_comes_out_of_either_thumbnail_address() {
        assert_eq!(cover_id(Some("/curation/projects/h/images/ab12/thumbnail?c=3f")).as_deref(), Some("ab12"));
        assert_eq!(cover_id(Some("/curation/projects/h/library/photos/ab12/thumbnail")).as_deref(), Some("ab12"));
        assert_eq!(cover_id(Some("/curation/projects/h/library/faces")), None);
        assert_eq!(cover_id(None), None);
    }
}
