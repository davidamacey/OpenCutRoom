//! `OpenProcessor`'s answers, holding only the fields cutroom uses. Coordinates, tracks and private notes have no
//! field here, so they are dropped while reading and can reach nothing.

use serde::Deserialize;

/// Photo or video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize, utoipa::ToSchema)]
#[schema(as = OpMediaKind)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    /// A still picture.
    Photo,
    /// A video.
    Video,
}

/// `GET /curation/projects`.
#[derive(Debug, Deserialize)]
pub struct Projects {
    /// The page.
    pub projects: Vec<Project>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
    /// The slug the server opens first.
    #[serde(default)]
    pub default_slug: Option<String>,
}

/// One project.
#[derive(Debug, Deserialize)]
pub struct Project {
    /// Name used in URLs.
    pub slug: String,
    /// Name shown to people.
    pub display_name: String,
    /// Free text.
    #[serde(default)]
    pub description: Option<String>,
    /// `workspace` or `library`.
    pub kind: String,
    /// Lifecycle state.
    pub status: String,
    /// Item counts.
    #[serde(default)]
    pub counts: Option<ProjectCounts>,
}

/// Counts of a project.
#[derive(Debug, Deserialize)]
pub struct ProjectCounts {
    /// Number of images.
    #[serde(default)]
    pub images: Option<u64>,
}

/// `GET L/albums`.
#[derive(Debug, Deserialize)]
pub struct Albums {
    /// The page.
    pub albums: Vec<Album>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One album.
#[derive(Debug, Deserialize)]
pub struct Album {
    /// Id.
    pub album_id: String,
    /// Title.
    pub title: String,
    /// Free text.
    #[serde(default)]
    pub description: Option<String>,
    /// `manual` or `favourites`.
    pub kind: String,
    /// Number of photos and videos.
    pub member_count: u64,
    /// Server-relative cover address.
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// A page of tiles: album photos and search.
#[derive(Debug, Deserialize)]
pub struct Tiles {
    /// The page.
    pub photos: Vec<Tile>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One tile of a grid.
#[derive(Debug, Deserialize)]
pub struct Tile {
    /// Id of the photo or video.
    pub image_id: String,
    /// Photo or video.
    pub media_kind: MediaKind,
    /// Local capture time.
    #[serde(default)]
    pub taken_local: Option<String>,
    /// Length of a video.
    #[serde(default)]
    pub duration_s: Option<f64>,
    /// Width over height.
    #[serde(default)]
    pub aspect: Option<f64>,
    /// Alternative text.
    #[serde(default)]
    pub alt: Option<String>,
    /// Marked as a favourite.
    #[serde(default)]
    pub favourite: bool,
    /// The span a search matched in a video.
    #[serde(default)]
    pub moment: Option<Moment>,
}

/// One span of a video that a search matched.
#[derive(Debug, Clone, Deserialize, serde::Serialize, utoipa::ToSchema)]
#[schema(as = OpMoment)]
pub struct Moment {
    /// Best second.
    pub t_s: f64,
    /// Start of the span.
    pub start_s: f64,
    /// End of the span.
    pub end_s: f64,
    /// `t_s` as clock words.
    #[serde(default)]
    pub time_words: Option<String>,
    /// Why it matched.
    #[serde(default)]
    pub why_words: Option<String>,
}

/// `GET L/videos`.
#[derive(Debug, Deserialize)]
pub struct Videos {
    /// The page.
    pub videos: Vec<VideoRow>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One video of the list.
#[derive(Debug, Deserialize)]
pub struct VideoRow {
    /// Id.
    pub image_id: String,
    /// Name of the original file.
    pub file_name: String,
    /// Length.
    #[serde(default)]
    pub duration_s: Option<f64>,
    /// Local capture time.
    #[serde(default)]
    pub taken_local: Option<String>,
}

/// `GET L/photos/{image_id}`: one photo or video.
#[derive(Debug, Deserialize)]
pub struct Detail {
    /// Id.
    pub image_id: String,
    /// Photo or video.
    pub media_kind: MediaKind,
    /// Name of the original file.
    pub file_name: String,
    /// Size of the original.
    #[serde(default)]
    pub file_size_bytes: Option<u64>,
    /// Pixel width.
    #[serde(default)]
    pub width: Option<f64>,
    /// Pixel height.
    #[serde(default)]
    pub height: Option<f64>,
    /// `present`, `moved` or `missing`.
    #[serde(default)]
    pub source_state: Option<String>,
    /// Caption a person wrote or a model made.
    #[serde(default)]
    pub caption: Option<String>,
    /// Capture facts; only the local time is read.
    #[serde(default)]
    pub capture: Option<Capture>,
    /// Place; only the label is read.
    #[serde(default)]
    pub place: Option<Place>,
    /// People in the picture, those a person hid among them.
    #[serde(default)]
    pub people: Vec<PhotoPerson>,
    /// What a person marked.
    #[serde(default)]
    pub annotations: Option<Annotations>,
    /// The stack of near copies the item is in.
    #[serde(default)]
    pub near_dup_group_id: Option<String>,
}

/// What a person marked on an item; only the favourite is read.
#[derive(Debug, Deserialize)]
pub struct Annotations {
    /// Marked as a favourite.
    #[serde(default)]
    pub favourite: bool,
}

/// Capture facts.
#[derive(Debug, Deserialize)]
pub struct Capture {
    /// Local capture time.
    #[serde(default)]
    pub taken_local: Option<String>,
}

/// A place.
#[derive(Debug, Deserialize)]
pub struct Place {
    /// The name.
    #[serde(default)]
    pub label: Option<String>,
}

/// A person of one picture.
#[derive(Debug, Deserialize)]
pub struct PhotoPerson {
    /// Id; without it nobody can tell whether the person is hidden.
    #[serde(default)]
    pub person_id: Option<String>,
    /// Set when somebody named the person.
    #[serde(default)]
    pub name: Option<String>,
}

/// `GET L/people`.
#[derive(Debug, Deserialize)]
pub struct People {
    /// The page.
    pub people: Vec<Person>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One person.
#[derive(Debug, Deserialize)]
pub struct Person {
    /// Id.
    pub person_id: String,
    /// Set when somebody named the person.
    #[serde(default)]
    pub name: Option<String>,
    /// Number of photos.
    #[serde(default)]
    pub photo_count: u64,
    /// Hidden by a person.
    #[serde(default)]
    pub hidden: bool,
}

/// `GET L/videos/{image_id}`: what the library's analysis stored. Read against release 0.7.0; the parts are optional, so
/// that a library without one of them still answers.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VideoDetail {
    /// Length.
    pub duration_s: Option<f64>,
    /// Where the analysis stands.
    pub analysis: Option<AnalysisStage>,
    /// Caption tracks.
    pub captions: Vec<CaptionTrack>,
    /// Objects followed through the video.
    pub objects: Vec<VideoObject>,
    /// The part a person kept.
    pub trim: Option<Span>,
    /// The part the library thinks best.
    pub highlight: Option<Highlight>,
}

/// Where a video's analysis stands.
#[derive(Debug, Deserialize)]
pub struct AnalysisStage {
    /// `off`, `waiting`, `analysing`, `done` or `refused`.
    pub state: String,
    /// The same as a sentence.
    #[serde(default)]
    pub words: Option<String>,
}

/// One caption track of a video.
#[derive(Debug, Deserialize)]
pub struct CaptionTrack {
    /// Id.
    pub caption_id: String,
    /// `embedded`, `sidecar` or `speech`.
    #[serde(default)]
    pub source: String,
    /// Number of cues.
    #[serde(default)]
    pub cue_count: u64,
}

/// A span of a video.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Span {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
}

/// An object class and when it is in view.
#[derive(Debug, Deserialize)]
pub struct VideoObject {
    /// The class.
    pub class_name: String,
    /// When.
    #[serde(default)]
    pub spans: Vec<Span>,
}

/// The library's best span of a video.
#[derive(Debug, Deserialize)]
pub struct Highlight {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
    /// 0 to 1.
    #[serde(default)]
    pub score: f64,
    /// Why, in words.
    #[serde(default)]
    pub reasons: Vec<String>,
}

/// `GET L/videos/{image_id}/people`. The library leaves hidden people out.
#[derive(Debug, Deserialize)]
pub struct VideoPeople {
    /// The people.
    #[serde(default)]
    pub people: Vec<VideoPerson>,
}

/// A person of one video.
#[derive(Debug, Deserialize)]
pub struct VideoPerson {
    /// Id.
    pub person_id: String,
    /// Set when somebody named the person.
    #[serde(default)]
    pub name: Option<String>,
    /// When.
    #[serde(default)]
    pub spans: Vec<Span>,
}

/// `GET L/videos/{image_id}/face_tracks`.
#[derive(Debug, Deserialize)]
pub struct FaceTracks {
    /// The page.
    #[serde(default)]
    pub tracks: Vec<FaceTrack>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One face followed through a video.
#[derive(Debug, Deserialize)]
pub struct FaceTrack {
    /// Start.
    pub start_s: f64,
    /// End.
    pub end_s: f64,
    /// The person the face was placed in.
    #[serde(default)]
    pub person_id: Option<String>,
    /// `confirmed` when a person said whose face it is; `assigned`, `suggested` or `unassigned` otherwise.
    #[serde(default)]
    pub state: Option<String>,
}

/// `GET L/videos/{image_id}/moments`: the spans that match a sentence, best first.
#[derive(Debug, Deserialize)]
pub struct VideoMoments {
    /// The spans.
    #[serde(default)]
    pub moments: Vec<Moment>,
}

/// `GET L/search/suggest`.
#[derive(Debug, Deserialize)]
pub struct Suggestions {
    /// The suggestions, best first.
    #[serde(default)]
    pub items: Vec<Suggestion>,
}

/// One suggestion.
#[derive(Debug, Deserialize)]
pub struct Suggestion {
    /// `place`, `person` and others.
    pub kind: String,
    /// The search terms it stands for.
    #[serde(default)]
    pub filter: serde_json::Map<String, serde_json::Value>,
}

/// `GET L/search/understand`: a sentence read as search terms.
#[derive(Debug, Deserialize)]
pub struct Understood {
    /// What each part was read as.
    #[serde(default)]
    pub chips: Vec<Chip>,
    /// The words left to search with.
    #[serde(default)]
    pub query: Option<String>,
    /// The terms of the applied chips.
    #[serde(default)]
    pub filter: serde_json::Map<String, serde_json::Value>,
    /// The library is not sure of its reading.
    #[serde(default)]
    pub unsure: bool,
}

/// One part of a sentence.
#[derive(Debug, Deserialize)]
pub struct Chip {
    /// Id.
    pub chip_id: String,
    /// `person`, `place`, `date` and others.
    pub kind: String,
    /// What it was read as.
    pub label: String,
    /// The words it was read from.
    #[serde(default)]
    pub typed: String,
    /// Its terms are in the filter.
    #[serde(default)]
    pub applied: bool,
    /// Its terms.
    #[serde(default)]
    pub filter: serde_json::Map<String, serde_json::Value>,
    /// Other readings.
    #[serde(default)]
    pub alternatives: Vec<ChipChoice>,
}

/// Another reading of a part of a sentence.
#[derive(Debug, Deserialize)]
pub struct ChipChoice {
    /// Id.
    pub chip_id: String,
    /// What it is.
    pub label: String,
}

/// `GET L/memories`.
#[derive(Debug, Deserialize)]
pub struct Memories {
    /// The page.
    pub memories: Vec<Memory>,
    /// Cursor of the next page.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One memory of the list.
#[derive(Debug, Deserialize)]
pub struct Memory {
    /// Id.
    pub memory_id: String,
    /// Title.
    pub title: String,
    /// Second line.
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Number of photos.
    #[serde(default)]
    pub photo_count: u64,
    /// Server-relative cover address.
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// `GET L/memories/{memory_id}/timeline`.
#[derive(Debug, Deserialize)]
pub struct MemoryTimeline {
    /// The stored edit.
    pub timeline: TimelineDocument,
}

/// `memory_timeline/1`.
#[derive(Debug, Deserialize)]
pub struct TimelineDocument {
    /// Always 1.
    pub version: u32,
    /// `landscape_1080p`, `portrait_1080p` or `square_1080p`.
    #[serde(default)]
    pub preset: String,
    /// Card before the shots.
    #[serde(default)]
    pub title_card: Option<TitleCard>,
    /// The chosen song, when one is.
    #[serde(default)]
    pub music: Option<Music>,
    /// The shots.
    pub items: Vec<Shot>,
    /// Card after the shots.
    #[serde(default)]
    pub end_card: Option<EndCard>,
}

/// The song of a memory's edit and how it plays.
#[derive(Debug, Deserialize)]
pub struct Music {
    /// A track of the library's music.
    pub track_id: String,
    /// Where in the song the film starts.
    #[serde(default)]
    pub start_s: f64,
    /// Its level.
    #[serde(default)]
    pub gain_db: f64,
    /// Seconds it takes to come in.
    #[serde(default)]
    pub fade_in_s: f64,
    /// Seconds it takes to go out.
    #[serde(default)]
    pub fade_out_s: f64,
}

/// `GET L/music`.
#[derive(Debug, Deserialize)]
pub struct MusicTracks {
    /// Every track, oldest first.
    pub tracks: Vec<MusicTrack>,
}

/// One track of the library's music.
#[derive(Debug, Deserialize)]
pub struct MusicTrack {
    /// Id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Artist.
    #[serde(default)]
    pub artist: String,
    /// Licence code (`own`, `public_domain`, `cc0`, `cc_by`, `other`).
    #[serde(default)]
    pub licence: String,
    /// Length in seconds.
    #[serde(default)]
    pub duration_s: f64,
    /// Tempo, once found.
    #[serde(default)]
    pub bpm: Option<f64>,
    /// Whether its beats were found.
    #[serde(default)]
    pub analysed: bool,
    /// `calm`, `warm`, `upbeat`, or none.
    #[serde(default)]
    pub mood: Option<String>,
}

/// `GET L/memories/{memory_id}/music/suggested`.
#[derive(Debug, Deserialize)]
pub struct MusicSuggested {
    /// The track a render of the memory would use.
    #[serde(default)]
    pub track: Option<MusicTrack>,
}

/// Title card.
#[derive(Debug, Deserialize)]
pub struct TitleCard {
    /// First line.
    pub title: String,
    /// Second line.
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Seconds on screen.
    pub duration_s: f64,
}

/// End card.
#[derive(Debug, Deserialize)]
pub struct EndCard {
    /// Lines of text.
    pub lines: Vec<String>,
    /// Seconds on screen.
    pub duration_s: f64,
}

/// One shot.
#[derive(Debug, Deserialize)]
pub struct Shot {
    /// The photo or video.
    pub image_id: String,
    /// Start on the timeline.
    pub start_s: f64,
    /// Length on the timeline.
    pub duration_s: f64,
    /// `cut`, `dissolve` or `slide`.
    #[serde(default)]
    pub transition: String,
    /// Length of the transition.
    #[serde(default)]
    pub transition_s: f64,
    /// Pan and zoom.
    #[serde(default)]
    pub motion: Option<Motion>,
    /// Title standing over the first shot of a chapter.
    #[serde(default)]
    pub chapter_title: Option<String>,
    /// Seconds that title stands.
    #[serde(default)]
    pub chapter_card_s: Option<f64>,
    /// Caption under the shot.
    #[serde(default)]
    pub caption: Option<String>,
    /// Set when the shot is one cell of a shared frame.
    #[serde(default)]
    pub split: Option<Split>,
    /// Set when the shot plays a video span.
    #[serde(default)]
    pub clip: Option<VideoSpan>,
}

/// Pan and zoom: start and end rectangles `[x0, y0, x1, y1]`, normalized.
#[derive(Debug, Deserialize)]
pub struct Motion {
    /// Start rectangle.
    pub from: [f64; 4],
    /// End rectangle.
    pub to: [f64; 4],
}

/// A cell of a shared frame.
#[derive(Debug, Deserialize)]
pub struct Split {
    /// Position, from 0.
    pub slot: u8,
    /// Number of cells.
    pub of: u8,
}

/// The span of a video a shot plays.
#[derive(Debug, Deserialize)]
pub struct VideoSpan {
    /// Start in the video.
    pub start_s: f64,
    /// End in the video.
    pub end_s: f64,
    /// Whether its own sound plays.
    #[serde(default)]
    pub with_sound: bool,
}
