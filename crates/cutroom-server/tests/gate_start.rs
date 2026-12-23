//! `cutroom serve` refuses to start on a home gate secret it cannot rely on, and says so without printing it.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Runs `cutroom serve` with `secret_file` and returns what it logged. Fails if it is still running after 30 s.
#[cfg(test)]
fn refused_start(data: &Path, secret_file: &Path) -> String {
    let mut cutroom = Command::new(env!("CARGO_BIN_EXE_cutroom"))
        .arg("serve")
        .env_clear()
        .env("CUTROOM_PASSWORD", "correct horse battery")
        .env("CUTROOM_DATA", data)
        .env("CUTROOM_BIND", "127.0.0.1:0")
        .env("CUTROOM_AGENT", "off")
        .env("CUTROOM_GATE_SECRET_FILE", secret_file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = cutroom.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(30) {
            cutroom.kill().unwrap();
            cutroom.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.is_some_and(|s| !s.success()), "cutroom started with {}", secret_file.display());
    let mut log = String::new();
    cutroom.stdout.take().unwrap().read_to_string(&mut log).unwrap();
    cutroom.stderr.take().unwrap().read_to_string(&mut log).unwrap();
    log
}

#[test]
fn a_short_gate_secret_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gate_secret");
    // 31 characters: one short.
    let secret = "0123456789012345678901234567890";
    std::fs::write(&file, format!("{secret}\n")).unwrap();
    let log = refused_start(&dir.path().join("data"), &file);
    assert!(log.contains("CUTROOM_GATE_SECRET_FILE must hold at least 32 characters"), "{log}");
    assert!(!log.contains(secret), "{log}");
}

#[test]
fn a_missing_gate_secret_file_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    let log = refused_start(&dir.path().join("data"), &dir.path().join("absent"));
    assert!(log.contains("CUTROOM_GATE_SECRET_FILE could not be read"), "{log}");
}
