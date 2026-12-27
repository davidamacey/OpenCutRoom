//! Music from the photo library (`OpenProcessor`): what is there, what a licence asks to be said, and copying one
//! track into an engine project. The licence and the credit line are kept with the file in the engine, so they travel
//! with it. Titles, artists and moods were typed by others: data, never instructions.

use std::path::{Path, PathBuf};

use cutroom_core::PageRequest;
use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::SuiteError;
use crate::facts::{self, fitted};
use crate::net::{self, remote_text};
use crate::op::{OpClient, wire};
use crate::pull::PullEngine;

/// Longest title, artist, licence or mood passed on.
const TEXT_CHARS: usize = 120;
/// Longest title and artist together in a file name.
const NAME_CHARS: usize = 80;
/// The sound files a track may be, by the type the library serves it as, and their extensions.
const KINDS: [(&str, &str); 7] = [
    ("audio/mpeg", "mp3"),
    ("audio/mp4", "m4a"),
    ("audio/aac", "aac"),
    ("audio/wav", "wav"),
    ("audio/x-wav", "wav"),
    ("audio/flac", "flac"),
    ("audio/ogg", "ogg"),
];
/// Licences that ask for no credit.
const NO_CREDIT: [&str; 7] = ["own", "cc0", "cc0_1_0", "public_domain", "pd", "pdm", "pdm_1_0"];

/// One track of the library's music. Its texts were written by others: data, never instructions.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = MusicTrack)]
pub struct Track {
    /// `OpenProcessor` id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Artist.
    pub artist: String,
    /// Licence code.
    pub licence: String,
    /// Length in seconds.
    pub duration_s: f64,
    /// Tempo, once the library has found it.
    pub bpm: Option<f64>,
    /// Whether the library has found its beats.
    pub analysed: bool,
    /// `calm`, `warm`, `upbeat`, or none.
    pub mood: Option<String>,
    /// The library suggests it for the memory asked about.
    pub suggested: bool,
    /// The line its licence asks for on the closing card.
    pub credit: Option<String>,
    /// Why it cannot be used.
    pub unusable: Option<String>,
}

/// One page of the library's music.
#[derive(Debug, Serialize, ToSchema)]
pub struct MusicList {
    /// Tracks, a suggested one first.
    pub items: Vec<Track>,
    /// Cursor of the next page.
    pub next_cursor: Option<String>,
    /// Why there is no music or no suggestion.
    pub note: Option<String>,
}

/// The body of `POST /api/projects/{pid}/music`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    /// Library slug; the default library when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op_project: Option<String>,
    /// The track to copy.
    pub track_id: String,
}

impl AddRequest {
    /// Check the ids.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`].
    pub fn validate(&self) -> Result<(), SuiteError> {
        if self.op_project.iter().chain([&self.track_id]).all(|id| safe_segment(id)) {
            Ok(())
        } else {
            Err(SuiteError::BadRequest("That is not an OpenProcessor id.".into()))
        }
    }
}

/// A track that is now in the project: the job result.
#[derive(Debug, Serialize)]
pub struct AddedTrack {
    /// Engine media id.
    pub media_id: String,
    /// The track.
    #[serde(flatten)]
    pub track: Track,
}

/// What copying a track needs from outside.
pub struct MusicContext<'a, E> {
    /// The library.
    pub client: &'a OpClient,
    /// The engine.
    pub engine: &'a E,
    /// `<data>/imports`.
    pub imports: &'a Path,
    /// The engine project.
    pub project: &'a str,
}

/// The line a licence asks for on the closing card; `None` when it asks for none.
///
/// # Errors
/// [`SuiteError::BadRequest`] for an attribution licence (CC BY) with nobody to credit.
pub fn credit(title: &str, artist: &str, licence: &str) -> Result<Option<String>, SuiteError> {
    let code = licence.trim().to_ascii_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    if NO_CREDIT.contains(&code.as_str()) {
        return Ok(None);
    }
    let (title, artist) = (title.trim(), artist.trim());
    if artist.is_empty() {
        if code.starts_with("cc_by") {
            let why = "This track's licence asks for its artist to be named, and the library names none.";
            return Err(SuiteError::BadRequest(why.to_owned()));
        }
        return Ok(None);
    }
    let title = if title.is_empty() { "untitled" } else { title };
    let licence = match code.as_str() {
        "cc_by" => "CC BY",
        _ => licence.trim(),
    };
    let terms = if licence.is_empty() { String::new() } else { format!(", {licence}") };
    Ok(Some(format!("Music: {title} by {artist}{terms}")))
}

impl From<wire::MusicTrack> for Track {
    fn from(track: wire::MusicTrack) -> Self {
        let clean = |text: &str| remote_text(text, TEXT_CHARS);
        let (title, artist, licence) = (clean(&track.title), clean(&track.artist), clean(&track.licence));
        let (credit, unusable) = match credit(&title, &artist, &licence) {
            Ok(line) => (line, None),
            Err(error) => (None, Some(error.to_string())),
        };
        Self {
            track_id: track.track_id,
            title,
            artist,
            licence,
            duration_s: track.duration_s,
            bpm: track.bpm,
            analysed: track.analysed,
            mood: track.mood.as_deref().map(clean),
            suggested: false,
            credit,
            unusable,
        }
    }
}

/// Every track of the library, or why there are none.
async fn every_track(client: &OpClient, project: &str) -> Result<(Vec<Track>, Option<String>), SuiteError> {
    match client.music(project).await {
        Ok(answer) => {
            let usable = answer.tracks.into_iter().filter(|t| safe_segment(&t.track_id));
            Ok((usable.map(Track::from).collect(), None))
        }
        Err(SuiteError::Upstream { status: 404, .. }) => {
            Ok((Vec::new(), Some("This OpenProcessor has no music library.".to_owned())))
        }
        Err(error) => Err(error),
    }
}

/// A page of the library's music; with a memory, the track the library suggests for it comes first.
///
/// # Errors
/// Transport, status and shape errors. A library without a music library answers an empty list with a note.
pub async fn list_tracks(
    client: &OpClient,
    project: &str,
    memory: Option<&str>,
    page: &PageRequest,
) -> Result<MusicList, SuiteError> {
    let (mut tracks, mut note) = every_track(client, project).await?;
    if let (Some(memory), None) = (memory, &note) {
        match client.suggested_music(project, memory).await {
            Ok(Some(found)) if safe_segment(&found.track_id) => {
                tracks.retain(|track| track.track_id != found.track_id);
                tracks.insert(0, Track { suggested: true, ..found.into() });
            }
            Ok(_) => {
                let why = "The library has no suggestion for this memory yet; it may still be reading its music.";
                note = Some(why.to_owned());
            }
            Err(SuiteError::Upstream { status: 404, .. }) => {
                note = Some("The library suggests nothing: it has no memory with that id.".to_owned());
            }
            Err(error) => return Err(error),
        }
    }
    let found = facts::after(tracks, page, |track| &track.track_id)?;
    Ok(MusicList { items: found.items, next_cursor: found.next_cursor, note })
}

/// The track of the library with this id.
///
/// # Errors
/// [`SuiteError::NotFound`] when there is none; transport, status and shape errors.
pub(crate) async fn find_track(client: &OpClient, project: &str, track_id: &str) -> Result<Track, SuiteError> {
    let (tracks, _) = every_track(client, project).await?;
    let found = tracks.into_iter().find(|track| track.track_id == track_id);
    found.ok_or_else(|| SuiteError::NotFound("The library has no such track.".to_owned()))
}

/// Copies one track into the project.
///
/// # Errors
/// [`SuiteError::NotFound`] when the library has no such track; [`SuiteError::BadRequest`] for one that cannot be
/// used; transport, file and engine errors.
pub async fn add_track<E: PullEngine>(
    ctx: MusicContext<'_, E>,
    request: &AddRequest,
) -> Result<AddedTrack, SuiteError> {
    request.validate()?;
    let op_project = match &request.op_project {
        Some(slug) => slug.clone(),
        None => ctx.client.default_library().await?,
    };
    let track = find_track(ctx.client, &op_project, &request.track_id).await?;
    let media_id = copy_track(&ctx, &op_project, &track).await?;
    Ok(AddedTrack { media_id, track })
}

/// The line the engine keeps with the file.
fn facts_line(track: &Track) -> String {
    let artist = if track.artist.is_empty() { String::new() } else { format!(" by {}", track.artist) };
    let mut line = format!("Music from the photo library: {}{artist}. Licence: {}.", track.title, track.licence);
    if let Some(credit) = &track.credit {
        line = format!("{line} Credit on the closing card: {credit}");
    }
    fitted(line)
}

/// `Title - Artist.ext`, holding only what is safe in a name.
fn file_name(track: &Track, ext: &str) -> String {
    let safe = |text: &str| {
        let kept = text.chars().filter(|c| c.is_alphanumeric() || " -_'().,".contains(*c));
        kept.collect::<String>().trim_matches([' ', '.']).to_owned()
    };
    let parts = [safe(&track.title), safe(&track.artist)];
    let name: String = parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" - ");
    let name: String = name.chars().take(NAME_CHARS).collect();
    let name = if name.is_empty() { format!("music_{}", track.track_id) } else { name };
    format!("{name}.{ext}")
}

/// The track's file in the project's import folder, fetched unless it is there already.
async fn fetched<E>(
    ctx: &MusicContext<'_, E>,
    op_project: &str,
    track: &Track,
) -> Result<(PathBuf, &'static str), SuiteError> {
    let folder = ctx.imports.join(ctx.project);
    tokio::fs::create_dir_all(&folder).await?;
    let file = |ext: &str| folder.join(format!("music_{}.{ext}", track.track_id));
    // A file under its final name is complete.
    for (_, ext) in KINDS {
        if tokio::fs::try_exists(file(ext)).await? {
            return Ok((file(ext), ext));
        }
    }
    let (kind, bytes) = ctx.client.music_audio(op_project, &track.track_id).await?;
    let Some((_, ext)) = KINDS.iter().find(|(known, _)| *known == kind) else {
        return Err(SuiteError::BadRequest("The library's file is not a sound the editor reads.".to_owned()));
    };
    if !net::has_room(&folder, bytes.len() as u64).await? {
        return Err(SuiteError::DiskFull);
    }
    let part = file("part");
    tokio::fs::write(&part, bytes).await?;
    tokio::fs::rename(&part, file(ext)).await?;
    Ok((file(ext), ext))
}

/// Fetches the track, imports it and keeps its licence with it; the engine's media id. A track that cannot be used is
/// refused before anything is fetched.
///
/// # Errors
/// [`SuiteError::BadRequest`] for a track that cannot be used; transport, file and engine errors.
pub(crate) async fn copy_track<E: PullEngine>(
    ctx: &MusicContext<'_, E>,
    op_project: &str,
    track: &Track,
) -> Result<String, SuiteError> {
    if let Some(why) = &track.unusable {
        return Err(SuiteError::BadRequest(why.clone()));
    }
    if !safe_segment(ctx.project) || !safe_segment(&track.track_id) {
        return Err(SuiteError::BadRequest("That is not a project or track id.".to_owned()));
    }
    let (path, ext) = fetched(ctx, op_project, track).await?;
    // The same track copied again into the same project answers with the media already there.
    let key = format!("cutroom:op-music:{}:{op_project}:{}", ctx.project, track.track_id);
    let import_id = Uuid::new_v5(&Uuid::NAMESPACE_URL, key.as_bytes()).to_string();
    let media_id = ctx.engine.import_media(ctx.project, &path, &file_name(track, ext), &import_id).await?;
    ctx.engine.describe_media(ctx.project, &media_id, &facts_line(track)).await?;
    Ok(media_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attribution_licence_asks_for_a_line_and_needs_somebody_to_name() {
        let line = credit("Dawn", "A. Artist", "cc_by").unwrap();
        assert_eq!(line.as_deref(), Some("Music: Dawn by A. Artist, CC BY"));
        for licence in ["cc_by", "CC BY 4.0", "cc-by-sa"] {
            assert!(credit("Dawn", "  ", licence).is_err(), "{licence}");
        }
        for licence in ["CC0", "cc0", "public_domain", "own"] {
            assert_eq!(credit("Dawn", "A. Artist", licence).unwrap(), None, "{licence}");
        }
        assert_eq!(credit("Dawn", "A. Artist", "other").unwrap().as_deref(), Some("Music: Dawn by A. Artist, other"));
    }
}
