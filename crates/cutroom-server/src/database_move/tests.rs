//! What the command decides from the files alone, before it reaches a database. The move itself is tested in `postgres`,
//! on a real server.

#[cfg(feature = "postgres-tests")]
mod postgres;

use std::path::PathBuf;

use cutroom_core::{DatabaseConfig, Secret};

use super::*;

/// An install in `dir` with a database host nothing listens at.
fn config(dir: &Path) -> Config {
    let mut config = Config::from_lookup(|key| match key {
        "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
        "CUTROOM_DATA" => Some(dir.display().to_string()),
        _ => None,
    })
    .unwrap();
    config.database = Some(DatabaseConfig {
        host: "127.0.0.1".into(),
        port: 1,
        name: "none".into(),
        user: "none".into(),
        password_file: PathBuf::new(),
        password: Secret::new("none"),
    });
    config
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

fn text(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

#[tokio::test]
async fn without_a_host_nothing_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config { database: None, ..config(dir.path()) };
    assert!(matches!(run(&config).await, Err(MoveError::NoDatabase)));
}

#[tokio::test]
async fn a_data_folder_that_is_not_there_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = run(&config(&dir.path().join("typo"))).await.unwrap_err();
    assert!(error.to_string().contains("typo"), "{error}");
}

/// The container's entrypoint makes an empty file.
#[tokio::test]
async fn an_install_without_data_has_nothing_to_move() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("cutroom.sqlite", "")]);
    assert!(matches!(run(&config(dir.path())).await.unwrap(), Moved::Nothing));
    write(dir.path(), &[("cutroom.sqlite.moved", "rows")]);
    assert!(matches!(run(&config(dir.path())).await.unwrap(), Moved::Before));
}

#[tokio::test]
async fn a_file_that_was_moved_before_is_never_written_over() {
    for name in ["cutroom.sqlite", "tool_keys.sqlite"] {
        let dir = tempfile::tempdir().unwrap();
        let moved = format!("{name}.moved");
        write(dir.path(), &[(name, "new"), (&moved, "old")]);
        let error = run(&config(dir.path())).await.unwrap_err();
        assert!(matches!(error, MoveError::BothThere { .. }), "{error}");
        assert_eq!([text(dir.path(), name), text(dir.path(), &moved)], ["new", "old"]);
    }
}

#[tokio::test]
async fn a_database_that_is_down_leaves_the_files_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("cutroom.sqlite", "rows")]);
    let error = run(&config(dir.path())).await.unwrap_err();
    assert!(error.to_string().contains("cannot be reached"), "{error}");
    assert!(error.advice().contains("Nothing was moved"));
    assert_eq!(text(dir.path(), "cutroom.sqlite"), "rows");
}

/// `./opencutroom.sh database move` starts the app on the files again after 1, and leaves it stopped after 3.
#[test]
fn the_exit_code_says_whether_the_app_may_go_on_with_the_files() {
    let file = || PathBuf::from("cutroom.sqlite");
    let maybe_moved = [
        MoveError::Rename { path: file(), source: std::io::ErrorKind::PermissionDenied.into() },
        TransferError::Unconfirmed(Error::Busy("gone")).into(),
    ];
    let not_moved = [
        MoveError::NoDatabase,
        MoveError::BothThere { file: file(), moved: file() },
        Error::Busy("gone").into(),
        TransferError::InUse(file()).into(),
        TransferError::NotEmpty("jobs").into(),
        TransferError::Differs { table: "jobs", read: 2, held: 1 }.into(),
    ];
    for (errors, code) in [(&maybe_moved[..], 3), (&not_moved, 1)] {
        for error in errors {
            assert_eq!(error.exit_code(), code, "{error}");
            assert_eq!(error.advice().contains("Do not start OpenCutRoom"), code == 3, "{error}");
        }
    }
}

/// Half renamed, a start without a database host would make a new, empty store beside the data.
#[tokio::test]
async fn when_one_file_cannot_be_renamed_neither_is() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("tool_keys.sqlite", "keys"), ("cutroom.sqlite", "rows")]);
    let mut files = [
        DataFile::find(dir.path().join("tool_keys.sqlite"), cutroom_tools::PART).await.unwrap(),
        DataFile::find(dir.path().join("cutroom.sqlite"), transfer::PART).await.unwrap(),
    ];
    files[1].moved = dir.path().join("no such folder/cutroom.sqlite.moved");
    let error = set_aside(&files).await.unwrap_err();
    assert!(matches!(error, MoveError::Rename { .. }) && error.advice().contains("run the command again"), "{error}");
    assert_eq!([text(dir.path(), "tool_keys.sqlite"), text(dir.path(), "cutroom.sqlite")], ["keys", "rows"]);
}
