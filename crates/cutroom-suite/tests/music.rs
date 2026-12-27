//! The library's music against the fake library and engine.

#[cfg(test)]
mod common;

use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{LIBRARY, client, get, ok};
use cutroom_core::PageRequest;
use cutroom_suite::music::{AddRequest, AddedTrack, MusicContext, MusicList, add_track, list_tracks};
use cutroom_suite::{PullEngine, PullResult, SuiteError};
use serde_json::{Value, json};
use wiremock::{MockServer, ResponseTemplate};

#[derive(Clone, Default)]
struct FakeEngine {
    imported: Arc<Mutex<Vec<(PathBuf, String)>>>,
    described: Arc<Mutex<Vec<(String, String)>>>,
}

#[cfg(test)]
impl PullEngine for FakeEngine {
    fn import_media(
        &self,
        _: &str,
        path: &Path,
        name: &str,
        _: &str,
    ) -> impl Future<Output = Result<String, SuiteError>> + Send {
        assert!(path.is_file(), "the engine is given a file that exists");
        self.imported.lock().unwrap().push((path.to_owned(), name.to_owned()));
        ready(Ok("media-1".to_owned()))
    }

    fn imported(&self, _: &str, _: &PullResult) -> impl Future<Output = ()> + Send {
        ready(())
    }

    fn describe_media(&self, _: &str, media: &str, facts: &str) -> impl Future<Output = Result<(), SuiteError>> + Send {
        self.described.lock().unwrap().push((media.to_owned(), facts.to_owned()));
        ready(Ok(()))
    }

    fn timeline(&self, _: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        ready(Ok(json!({ "tracks": [] })))
    }

    fn propose_change(&self, _: &str, _: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        ready(Err(SuiteError::Internal("adding music proposes nothing".into())))
    }
}

#[cfg(test)]
fn track(id: &str, title: &str, artist: &str, licence: &str) -> Value {
    json!({"track_id": id, "title": title, "artist": artist, "licence": licence, "duration_s": 142.0,
           "bpm": 96.0, "analysed": true, "mood": "calm"})
}

#[cfg(test)]
async fn library(tracks: &[Value]) -> MockServer {
    let server = MockServer::start().await;
    get(&server, &format!("{LIBRARY}/music"), ok(json!({ "tracks": tracks }))).await;
    server
}

#[cfg(test)]
async fn audio(server: &MockServer, id: &str) {
    let sound = ResponseTemplate::new(200).set_body_raw(b"ID3sound".to_vec(), "audio/mpeg");
    get(server, &format!("{LIBRARY}/music/{id}/audio"), sound).await;
}

#[cfg(test)]
async fn list(server: &MockServer, memory: Option<&str>, cursor: Option<&str>, limit: u32) -> MusicList {
    let page = PageRequest::new(cursor.map(str::to_owned), Some(limit)).unwrap();
    list_tracks(&client(server), "family", memory, &page).await.unwrap()
}

#[cfg(test)]
async fn add(server: &MockServer, engine: &FakeEngine, imports: &Path, id: &str) -> Result<AddedTrack, SuiteError> {
    let client = client(server);
    let ctx = MusicContext { client: &client, engine, imports, project: "proj1" };
    let request = AddRequest { op_project: Some("family".into()), track_id: id.into() };
    add_track(ctx, &request).await
}

#[cfg(test)]
fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[tokio::test]
async fn the_memorys_suggestion_comes_first_and_the_list_pages() {
    let tracks = [track("a", "Dawn", "A", "cc0"), track("b", "Noon", "B", "cc_by"), track("c", "Dusk", "C", "cc0")];
    let server = library(&tracks).await;
    let suggested = ok(json!({ "track": track("b", "Noon", "B", "cc_by") }));
    get(&server, &format!("{LIBRARY}/memories/m1/music/suggested"), suggested).await;

    let first = list(&server, Some("m1"), None, 2).await;
    let ids: Vec<_> = first.items.iter().map(|t| (t.track_id.as_str(), t.suggested)).collect();
    assert_eq!(ids, [("b", true), ("a", false)]);
    assert_eq!(first.items[0].credit.as_deref(), Some("Music: Noon by B, CC BY"));
    assert_eq!(first.items[0].bpm, Some(96.0));
    let next = list(&server, Some("m1"), first.next_cursor.as_deref(), 2).await;
    assert_eq!(next.items.iter().map(|t| t.track_id.as_str()).collect::<Vec<_>>(), ["c"]);
    assert_eq!(next.next_cursor, None);
}

#[tokio::test]
async fn a_library_without_music_or_a_suggestion_says_so() {
    let bare = MockServer::start().await;
    let none = list(&bare, None, None, 20).await;
    assert!(none.items.is_empty() && none.note.is_some(), "{none:?}");

    let server = library(&[track("a", "Dawn", "A", "cc0")]).await;
    get(&server, &format!("{LIBRARY}/memories/m1/music/suggested"), ok(json!({ "track": null }))).await;
    let answer = list(&server, Some("m1"), None, 20).await;
    assert_eq!(answer.items.len(), 1);
    assert!(answer.note.unwrap().contains("suggestion"));
}

#[tokio::test]
async fn a_track_is_copied_once_with_its_licence_kept_with_it() {
    let server = library(&[track("a", "Dawn: at/sea", "A. Artist", "cc_by")]).await;
    audio(&server, "a").await;
    let (engine, imports) = (FakeEngine::default(), scratch());

    let added = add(&server, &engine, imports.path(), "a").await.unwrap();

    assert_eq!(added.media_id, "media-1");
    assert_eq!(added.track.credit.as_deref(), Some("Music: Dawn: at/sea by A. Artist, CC BY"));
    let (path, name) = engine.imported.lock().unwrap()[0].clone();
    assert_eq!(path, imports.path().join("proj1/music_a.mp3"));
    assert_eq!(std::fs::read(&path).unwrap(), b"ID3sound");
    assert_eq!(name, "Dawn atsea - A. Artist.mp3");
    let (media, line) = engine.described.lock().unwrap()[0].clone();
    assert_eq!(media, "media-1");
    assert!(line.contains("cc_by") && line.contains("Music: Dawn: at/sea by A. Artist, CC BY"), "{line}");

    add(&server, &engine, imports.path(), "a").await.unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.iter().filter(|r| r.url.path().ends_with("/audio")).count(), 1);
}

#[tokio::test]
async fn a_cc_by_track_without_attribution_is_refused_and_not_fetched() {
    let server = library(&[track("a", "Dawn", "", "cc_by")]).await;
    audio(&server, "a").await;
    let (engine, imports) = (FakeEngine::default(), scratch());

    let refused = add(&server, &engine, imports.path(), "a").await;

    assert!(matches!(refused, Err(SuiteError::BadRequest(_))), "{refused:?}");
    assert!(engine.imported.lock().unwrap().is_empty());
    let requests = server.received_requests().await.unwrap();
    assert!(requests.iter().all(|r| !r.url.path().ends_with("/audio")));
    assert!(list(&server, None, None, 5).await.items[0].unusable.is_some());
    assert!(matches!(add(&server, &engine, imports.path(), "gone").await, Err(SuiteError::NotFound(_))));
}
