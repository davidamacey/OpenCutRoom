//! Holds what the page sends through `/engine/*` to what it may do (review D2).
//!
//! The engine trusts the desktop: its import, relink, learn, LUT, transition, kit and style routes copy any absolute
//! path they are given (`{path}`, `{paths}`, `{folder}`, `{sources}`; Scarlet `apps/server/src/routes/mediaImportAccess.ts`,
//! `libraryAccess.test.ts`). Through the proxy a signed-in page could copy `cutroom.sqlite` or Claude's sign-in into a
//! project and download it. So the proxy reads JSON bodies that name a path and lets one through only when the path,
//! with its links resolved, lies inside a media folder or one of cutroom's own import folders.
//!
//! The engine's settings also name a program it runs (`transcription.whisperCppPath`), a file it opens
//! (`transcription.whisperModelPath`) and folders it offers (`remoteVideoFolders`), and Scarlet refuses those only when
//! headless (`apps/server/src/routes/settings.ts`). So the page may write only the settings it has a control for.
//! cutroom's own writes go to the engine directly (`EngineClient::update_settings`), not through the proxy.
//!
//! The guard fails closed: a JSON body it cannot read whole is refused, never forwarded.

use std::path::{Path, PathBuf};

use cutroom_core::paths::{resolved, resolved_all};
use serde_json::Value;

/// Largest JSON body the proxy reads to check on most routes: the engine's own JSON limit (`jsonBody`, 2 MiB).
pub const BODY_MAX: usize = 2 * 1024 * 1024;
/// Largest whole-timeline body: the engine's `TIMELINE_JSON_BYTES` (Scarlet `apps/server/src/routes/util.ts`), its limit
/// on a proposed change and an OTIO import.
pub const TIMELINE_BODY_MAX: usize = 32 * 1024 * 1024;
/// Keys whose string values the engine reads as files or folders.
const PATH_KEYS: [&str; 5] = ["path", "paths", "folder", "folders", "sources"];
/// The engine settings the page writes (`frontend/src/lib/components/settings/ai/engineDefault.ts`).
const PAGE_SETTINGS: [&str; 1] = ["defaultAgent"];
/// The byte-order mark the engine's `TextDecoder` drops from the start of a body.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Why a body may not go to the engine.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The guard cannot read it, so it cannot tell what it asks for.
    Unreadable,
    /// It names a file outside the import folders.
    Path(String),
    /// It writes an engine setting the page may not.
    Setting(String),
}

/// Folders an engine import may read from: the media roots, and `<data>/imports` and `<data>/generated` (pulled
/// originals and generated takes).
#[must_use]
pub fn import_roots(media_roots: &[PathBuf], data_dir: &Path) -> Vec<PathBuf> {
    let mut roots = media_roots.to_vec();
    roots.push(data_dir.join("imports"));
    roots.push(data_dir.join("generated"));
    roots
}

/// A string the engine would take as a local file: absolute on any system, a UNC path, or `~`.
fn looks_like_a_file(value: &str) -> bool {
    let drive = value.len() >= 3
        && value.as_bytes()[0].is_ascii_alphabetic()
        && value.as_bytes()[1] == b':'
        && matches!(value.as_bytes()[2], b'\\' | b'/');
    value.starts_with(['/', '\\', '~']) || drive || Path::new(value).is_absolute()
}

/// Every file-like string under a path key of `body`, however deep: the parser's own nesting limit (128) bounds it.
fn named_paths(body: &Value, out: &mut Vec<String>) {
    match body {
        Value::Object(map) => {
            for (key, value) in map {
                if PATH_KEYS.contains(&key.as_str()) {
                    match value {
                        Value::String(s) => out.push(s.clone()),
                        Value::Array(items) => out.extend(items.iter().filter_map(Value::as_str).map(str::to_owned)),
                        _ => {}
                    }
                }
                named_paths(value, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| named_paths(item, out)),
        _ => {}
    }
}

/// Whether a body that starts with `head` is JSON the engine would parse: `Some(true)` for an object or array,
/// `Some(false)` for anything else, `None` while `head` is only a byte-order mark (or part of one) and white space.
#[must_use]
pub fn starts_json(head: &[u8]) -> Option<bool> {
    if BOM.starts_with(head) {
        return None;
    }
    let text = head.strip_prefix(BOM).unwrap_or(head);
    let first = text.iter().find(|b| !b.is_ascii_whitespace())?;
    Some(matches!(first, b'{' | b'['))
}

/// A JSON body as the engine reads it. `serde_json` refuses some of what the engine's `TextDecoder` and `JSON.parse`
/// take (a lone surrogate, invalid UTF-8, a number out of range, nesting over 128), so a failure refuses the request.
fn parsed(body: &[u8]) -> Result<Value, Refused> {
    serde_json::from_slice(body.strip_prefix(BOM).unwrap_or(body)).map_err(|_| Refused::Unreadable)
}

/// Whether an engine request body may go through: `None` when it may, else why not. A body that does not start as JSON
/// is left to the engine.
pub async fn refused_path(body: &[u8], roots: &[PathBuf]) -> Option<Refused> {
    if starts_json(body) != Some(true) {
        return None;
    }
    // A whole timeline is up to 32 MiB: parsing it would hold an async thread too long.
    let owned = body.to_vec();
    let json = match tokio::task::spawn_blocking(move || parsed(&owned)).await {
        Ok(Ok(json)) => json,
        Ok(Err(refused)) => return Some(refused),
        Err(error) => {
            tracing::warn!(%error, "checking a request body stopped");
            return Some(Refused::Unreadable);
        }
    };
    let mut named = Vec::new();
    named_paths(&json, &mut named);
    let real_roots = resolved_all(roots).await;
    for value in named.into_iter().filter(|v| looks_like_a_file(v)) {
        let path = Path::new(&value);
        let plain = path.is_absolute() && !path.components().any(|c| c == std::path::Component::ParentDir);
        if !plain {
            return Some(Refused::Path(value));
        }
        let real = resolved(path).await;
        if !real_roots.iter().any(|root| real.starts_with(root)) {
            return Some(Refused::Path(value));
        }
    }
    None
}

/// Whether the page may send `body` to the engine's settings: `None` when it may, else why not.
#[must_use]
pub fn refused_setting(body: &[u8]) -> Option<Refused> {
    // The engine takes an empty body as `{}`.
    if body.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    match parsed(body) {
        Ok(Value::Object(patch)) => {
            patch.keys().find(|key| !PAGE_SETTINGS.contains(&key.as_str())).cloned().map(Refused::Setting)
        }
        _ => Some(Refused::Unreadable),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use serde_json::json;

    use super::*;

    fn body(value: &Value) -> Vec<u8> {
        serde_json::to_vec(value).unwrap_or_default()
    }

    #[tokio::test]
    async fn only_paths_inside_the_roots_pass() {
        let dir = tempfile::tempdir().expect("dir");
        let media = dir.path().join("media");
        let data = dir.path().join("data");
        std::fs::create_dir_all(media.join("trip")).expect("media");
        std::fs::create_dir_all(data.join("imports/p1")).expect("imports");
        std::fs::write(data.join("cutroom.sqlite"), b"keys").expect("db");
        std::os::unix::fs::symlink(data.join("cutroom.sqlite"), media.join("trip/innocent.mov")).expect("link");
        let roots = import_roots(std::slice::from_ref(&media), &data);
        let inside = media.join("trip/a.mov").display().to_string();
        let pulled = data.join("imports/p1/b.mov").display().to_string();

        assert_eq!(refused_path(&body(&json!({"path": inside})), &roots).await, None);
        assert_eq!(refused_path(&body(&json!({"paths": [inside, pulled]})), &roots).await, None);
        assert_eq!(refused_path(&body(&json!({"name": "/not/a/path/key"})), &roots).await, None);
        assert_eq!(refused_path(b"--multipart--", &roots).await, None);

        let secret = data.join("cutroom.sqlite").display().to_string();
        assert_eq!(refused_path(&body(&json!({"path": secret})), &roots).await, Some(Refused::Path(secret.clone())));
        let nested = json!({"file": {"path": "/proc/self/environ"}});
        assert_eq!(refused_path(&body(&nested), &roots).await, Some(Refused::Path("/proc/self/environ".into())));
        let linked = media.join("trip/innocent.mov").display().to_string();
        assert_eq!(refused_path(&body(&json!({"path": linked})), &roots).await, Some(Refused::Path(linked)));
        let climb = format!("{}/../data/cutroom.sqlite", media.display());
        assert_eq!(refused_path(&body(&json!({"folder": climb})), &roots).await, Some(Refused::Path(climb)));
        let home = Some(Refused::Path("~/.ssh/id".into()));
        assert_eq!(refused_path(&body(&json!({"path": "~/.ssh/id"})), &roots).await, home);
    }

    /// The other engine bodies that name a file or folder, as its schemas have them (Scarlet `routes/luts.ts`, `kits.ts`,
    /// `projectBackups.ts`, `learn.ts`, `styleGuides.ts`, `watchedFolders.ts`, `devices.ts`).
    #[tokio::test]
    async fn every_engine_body_that_names_a_file_is_held_to_the_folders() {
        for outside in [
            json!({"path": "/etc/look.cube", "name": "Look"}),
            json!({"path": "/etc/house.scarletkit", "digest": "d", "choices": {}, "preferences": {}}),
            json!({"folder": "/etc", "jobId": "9f1c2f4e-0f5b-4f0e-9a55-0d8f4f1f2f11", "includeExport": true}),
            json!({"folder": "/etc", "recursive": true, "mediaFolder": "Trip"}),
            json!({"destination": "d", "projectId": "p", "sources": ["https://example.com/a", "/etc/passwd"]}),
        ] {
            assert!(refused(&body(&outside)).await, "{outside}");
        }
        for allowed in [
            // A LUT of the project or the library: the engine looks it up in those folders only (`resolveLutFile`).
            json!({"projectId": "p", "lutFile": "looks/warm.cube"}),
            json!({"watching": "auto", "transcriptionProvider": "whispercpp"}),
            json!({"sources": ["https://example.com/a"]}),
        ] {
            assert!(!refused(&body(&allowed)).await, "{allowed}");
        }
    }

    /// Whether the guard refuses `body`, with a media folder that does not hold `/etc`.
    async fn refused(body: &[u8]) -> bool {
        let roots = import_roots(&["/nowhere/media".into()], Path::new("/nowhere/data"));
        refused_path(body, &roots).await.is_some()
    }

    // The next four are bodies the engine's `TextDecoder` + `JSON.parse` take and serde_json does not.

    #[tokio::test]
    async fn a_lone_surrogate_does_not_get_a_path_past_the_guard() {
        assert!(refused(br#"{"path":"/etc/passwd","x":"\ud800"}"#).await);
    }

    #[tokio::test]
    async fn invalid_utf8_does_not_get_a_path_past_the_guard() {
        assert!(refused(b"{\"path\":\"/etc/passwd\",\"x\":\"\xFF\"}").await);
    }

    #[tokio::test]
    async fn nesting_over_the_parser_limit_does_not_get_a_path_past_the_guard() {
        let body = format!(r#"{{"path":"/etc/passwd","x":{}{}}}"#, "[".repeat(200), "]".repeat(200));
        assert!(refused(body.as_bytes()).await);
    }

    #[tokio::test]
    async fn a_number_out_of_range_does_not_get_a_path_past_the_guard() {
        assert!(refused(br#"{"path":"/etc/passwd","x":1e400}"#).await);
    }

    #[tokio::test]
    async fn a_byte_order_mark_does_not_get_a_path_past_the_guard() {
        assert!(refused(b"\xEF\xBB\xBF{\"path\":\"/etc/passwd\"}").await);
    }

    #[tokio::test]
    async fn a_deeply_nested_path_is_still_checked() {
        let body = format!(r#"{}{{"path":"/etc/passwd"}}{}"#, r#"{"a":["#.repeat(20), "]}".repeat(20));
        assert!(refused(body.as_bytes()).await);
    }

    #[test]
    fn part_of_a_byte_order_mark_does_not_decide() {
        assert_eq!(starts_json(b"\xEF"), None);
        assert_eq!(starts_json(b"\xEF\xBB"), None);
    }

    #[test]
    fn json_is_known_by_its_first_character_whatever_the_label() {
        assert_eq!(starts_json(b"  \n"), None);
        assert_eq!(starts_json(b"\xEF\xBB\xBF {\"path\""), Some(true));
        assert_eq!(starts_json(b"[1]"), Some(true));
        assert_eq!(starts_json(b"--boundary\r\n"), Some(false));
    }
}
