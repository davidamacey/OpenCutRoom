//! Keeps the assistant's tools away from cutroom's secrets (review B12).
//!
//! A transcript or an OCR line is untrusted model input: a prompt in it could have Claude Code read cutroom's keys
//! and send them out. In the web build Claude Code's user settings live in `CLAUDE_CONFIG_DIR`, which cutroom owns,
//! so cutroom writes `settings.json` there with:
//!
//! - `permissions.deny` `Read(//<absolute path>)` rules: the double slash is an absolute path (code.claude.com/docs/en/
//!   permissions, path patterns). They bind the Read tool and the Bash file commands Claude Code recognises, and deny
//!   rules from every settings source combine, so Scarlet's runner `--settings` cannot allow them back (code.claude.com/
//!   docs/en/settings: "Claude Code combines the lists instead of picking one"; deny is evaluated first).
//! - `sandbox.credentials`: the same files and cutroom's variables denied inside the sandbox (code.claude.com/docs/en/
//!   sandbox-setup, `credentials.files` and `credentials.envVars` with `"mode": "deny"`).
//!
//! Other keys the file holds are kept; our entries are added once.

use std::path::{Path, PathBuf};

use cutroom_core::config::SECRET_VARS;
use serde_json::{Map, Value, json};

/// Variables the sandbox must not show: every secret `cutroom` reads, and the token it makes for its tools. The
/// children never inherit them; this is the second wall.
fn denied_vars() -> impl Iterator<Item = &'static str> {
    SECRET_VARS.into_iter().chain(["CUTROOM_API_TOKEN"])
}

/// The `Read(...)` rule for an absolute path; a folder covers everything in it.
fn read_rule(path: &Path, folder: bool) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_end_matches('/');
    let abs = if text.starts_with('/') { format!("/{text}") } else { format!("//{text}") };
    if folder { format!("Read({abs}/**)") } else { format!("Read({abs})") }
}

/// What must stay unread: files (`false`) and whole folders (`true`).
#[derive(Clone, Debug, Default)]
pub struct Guarded {
    /// Single files, for example `cutroom.sqlite`.
    pub files: Vec<PathBuf>,
    /// Folders, for example Claude's own sign-in folder.
    pub folders: Vec<PathBuf>,
}

fn push_unique(list: &mut Vec<Value>, value: Value) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// The array under `key` (a new one when missing or not an array), changed by `change`.
fn edit_array(parent: &mut Map<String, Value>, key: &str, change: impl FnOnce(&mut Vec<Value>)) {
    let mut items = match parent.remove(key) {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    change(&mut items);
    parent.insert(key.to_owned(), Value::Array(items));
}

/// The object under `key` (a new one when missing or not an object), changed by `change`.
fn edit_object(parent: &mut Map<String, Value>, key: &str, change: impl FnOnce(&mut Map<String, Value>)) {
    let mut map = match parent.remove(key) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    change(&mut map);
    parent.insert(key.to_owned(), Value::Object(map));
}

/// `existing` (Claude Code's `settings.json`, or `Null`) with the deny entries for `guarded` added.
#[must_use]
pub fn deny_settings(existing: Value, guarded: &Guarded) -> Value {
    let mut root = match existing {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let rules: Vec<String> = guarded
        .files
        .iter()
        .map(|f| read_rule(f, false))
        .chain(guarded.folders.iter().map(|d| read_rule(d, true)))
        .chain(["Read(//proc/*/environ)".to_owned(), "Read(//proc/*/task/*/environ)".to_owned()])
        .collect();
    edit_object(&mut root, "permissions", |permissions| {
        edit_array(permissions, "deny", |deny| rules.iter().for_each(|rule| push_unique(deny, json!(rule))));
    });
    edit_object(&mut root, "sandbox", |sandbox| {
        edit_object(sandbox, "credentials", |credentials| {
            edit_array(credentials, "files", |files| {
                for path in guarded.files.iter().chain(&guarded.folders) {
                    push_unique(files, json!({ "path": path.to_string_lossy(), "mode": "deny" }));
                }
            });
            edit_array(credentials, "envVars", |vars| {
                for name in denied_vars() {
                    push_unique(vars, json!({ "name": name, "mode": "deny" }));
                }
            });
        });
    });
    Value::Object(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_guarded_path_is_denied_and_other_settings_stay() {
        let guarded = Guarded {
            files: vec!["/data/cutroom.sqlite".into(), "/data/library/access-token".into()],
            folders: vec!["/data/ai".into()],
        };
        let existing = json!({"theme": "dark", "permissions": {"deny": ["Read(./.env)"], "allow": ["Bash(ls)"]}});
        let once = deny_settings(existing, &guarded);
        let twice = deny_settings(once.clone(), &guarded);
        assert_eq!(once, twice, "writing again adds nothing");
        let deny: Vec<&str> =
            once["permissions"]["deny"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        for rule in [
            "Read(./.env)",
            "Read(//data/cutroom.sqlite)",
            "Read(//data/library/access-token)",
            "Read(//data/ai/**)",
            "Read(//proc/*/environ)",
        ] {
            assert!(deny.contains(&rule), "{rule} missing from {deny:?}");
        }
        assert_eq!(once["theme"], "dark");
        assert_eq!(once["permissions"]["allow"][0], "Bash(ls)");
        let files = once["sandbox"]["credentials"]["files"].as_array().unwrap();
        assert!(files.contains(&json!({"path": "/data/ai", "mode": "deny"})));
        let vars = once["sandbox"]["credentials"]["envVars"].as_array().unwrap();
        assert!(vars.contains(&json!({"name": "CUTROOM_PASSWORD", "mode": "deny"})));
    }

    #[test]
    fn every_secret_variable_cutroom_reads_is_denied_in_the_sandbox() {
        let settings = deny_settings(Value::Null, &Guarded::default());
        let vars = settings["sandbox"]["credentials"]["envVars"].as_array().unwrap();
        for name in cutroom_core::config::SECRET_VARS.iter().chain(&["CUTROOM_API_TOKEN"]) {
            assert!(vars.contains(&json!({"name": name, "mode": "deny"})), "{name} can be read in the sandbox");
        }
    }

    #[test]
    fn a_windows_path_becomes_an_absolute_rule() {
        assert_eq!(read_rule(Path::new("C:\\Users\\o\\data"), true), "Read(//C:/Users/o/data/**)");
    }
}
