//! Keeps engine imports through `/engine/*` inside the media folders (review D2).
//!
//! The engine trusts the desktop: its import, relink, learn, LUT, transition, kit and style routes copy any absolute
//! path they are given (`{path}`, `{paths}`, `{folder}`; Scarlet `apps/server/src/routes/mediaImportAccess.ts`,
//! `libraryAccess.test.ts`). Through the proxy a signed-in page could copy `cutroom.sqlite` or Claude's sign-in into a
//! project and download it. So the proxy reads JSON bodies that name a path and lets one through only when the path,
//! with its links resolved, lies inside a media folder or one of cutroom's own import folders.

use std::path::{Path, PathBuf};

use cutroom_core::paths::{resolved, resolved_all};
use serde_json::Value;

/// Largest JSON body the proxy reads to check: the engine's own JSON limit (`jsonBody`, 2 MiB).
pub const BODY_MAX: usize = 2 * 1024 * 1024;
/// Keys whose string values the engine reads as files or folders.
const PATH_KEYS: [&str; 4] = ["path", "paths", "folder", "folders"];
/// How deep into a body the check looks.
const DEPTH_MAX: usize = 8;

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

/// Every file-like string under a path key of `body`.
fn named_paths(body: &Value, depth: usize, out: &mut Vec<String>) {
    if depth > DEPTH_MAX {
        return;
    }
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
                named_paths(value, depth + 1, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| named_paths(item, depth + 1, out)),
        _ => {}
    }
}

/// Whether a body that starts with `head` is JSON the engine would parse: `Some(true)` for an object or array,
/// `Some(false)` for anything else, `None` while `head` is only a byte-order mark and white space.
#[must_use]
pub fn starts_json(head: &[u8]) -> Option<bool> {
    // The engine decodes with `TextDecoder`, which drops a leading byte-order mark.
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let first = text.iter().find(|b| !b.is_ascii_whitespace())?;
    Some(matches!(first, b'{' | b'['))
}

/// Whether an engine request body may go through: `None` when it may, else the path it named outside `roots`.
/// A body that is not JSON is left to the engine.
pub async fn refused_path(body: &[u8], roots: &[PathBuf]) -> Option<String> {
    let Ok(json) = serde_json::from_slice::<Value>(body) else { return None };
    let mut named = Vec::new();
    named_paths(&json, 0, &mut named);
    let real_roots = resolved_all(roots).await;
    for value in named.into_iter().filter(|v| looks_like_a_file(v)) {
        let path = Path::new(&value);
        let plain = path.is_absolute() && !path.components().any(|c| c == std::path::Component::ParentDir);
        if !plain {
            return Some(value);
        }
        let real = resolved(path).await;
        if !real_roots.iter().any(|root| real.starts_with(root)) {
            return Some(value);
        }
    }
    None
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
        assert_eq!(refused_path(&body(&json!({"path": secret})), &roots).await, Some(secret.clone()));
        let nested = json!({"file": {"path": "/proc/self/environ"}});
        assert_eq!(refused_path(&body(&nested), &roots).await.as_deref(), Some("/proc/self/environ"));
        let linked = media.join("trip/innocent.mov").display().to_string();
        assert_eq!(refused_path(&body(&json!({"path": linked})), &roots).await, Some(linked));
        let climb = format!("{}/../data/cutroom.sqlite", media.display());
        assert_eq!(refused_path(&body(&json!({"folder": climb})), &roots).await, Some(climb));
        assert_eq!(refused_path(&body(&json!({"path": "~/.ssh/id"})), &roots).await.as_deref(), Some("~/.ssh/id"));
    }

    #[test]
    fn json_is_known_by_its_first_character_whatever_the_label() {
        assert_eq!(starts_json(b"  \n"), None);
        assert_eq!(starts_json(b"\xEF\xBB\xBF {\"path\""), Some(true));
        assert_eq!(starts_json(b"[1]"), Some(true));
        assert_eq!(starts_json(b"--boundary\r\n"), Some(false));
    }
}
