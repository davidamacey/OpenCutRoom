//! What cutroom passes on from `OpenProcessor`. Each type here is built field by field from the wire types, so
//! only what is named goes to the browser, the job record and the assistant: place names, never coordinates, and
//! only people somebody has named. `OpenProcessor` does not say whether a person also confirmed each face match,
//! and the pages say that names come from the library (build plan C3).

use cutroom_core::id::safe_segment;
use serde::Serialize;

use crate::op::wire;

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

/// One item: the place label and the named people, nothing else about where or who.
#[must_use]
pub fn detail(answer: wire::Detail) -> ItemDetail {
    ItemDetail {
        image_id: answer.image_id,
        kind: answer.media_kind,
        file_name: answer.file_name,
        taken_local: answer.capture.and_then(|c| c.taken_local),
        place: filled(answer.place.and_then(|p| p.label)),
        people: answer.people.into_iter().filter_map(|p| filled(p.name)).collect(),
        caption: filled(answer.caption),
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
                       {"person_id": "3", "name": "  "}],
            "annotations": {"hidden": false}
        }))
        .unwrap();
        let out = serde_json::to_string(&detail(wire)).unwrap();
        assert!(out.contains("Lisbon, Portugal"), "{out}");
        assert!(out.contains(r#""people":["Ana"]"#), "{out}");
        for secret in ["38.7223", "9.1393", "location", "point", "person_id"] {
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
    fn cover_id_comes_out_of_either_thumbnail_address() {
        assert_eq!(cover_id(Some("/curation/projects/h/images/ab12/thumbnail?c=3f")).as_deref(), Some("ab12"));
        assert_eq!(cover_id(Some("/curation/projects/h/library/photos/ab12/thumbnail")).as_deref(), Some("ab12"));
        assert_eq!(cover_id(Some("/curation/projects/h/library/faces")), None);
        assert_eq!(cover_id(None), None);
    }
}
