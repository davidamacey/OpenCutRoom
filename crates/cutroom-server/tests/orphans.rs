//! Review T2: a `cutroom` killed with SIGKILL leaves no engine, assistant host or Claude Code process behind.
//!
//! Needs a real engine and assistant host, so it is ignored by default; the wave runs it inside the image:
//!
//! ```text
//! CUTROOM_PASSWORD=... CUTROOM_DATA=/tmp/cutroom-t2 CUTROOM_SCARLET=/app/engine/.scarlet \
//!   cargo test -p cutroom-server --test orphans -- --ignored
//! ```
//!
//! It reads the process table from `/proc`, so it runs on Linux only.
#![cfg(target_os = "linux")]

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `(pid, parent pid)` of every process now.
fn processes() -> Vec<(u32, u32)> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            // `pid (comm) state ppid ...`; comm may hold spaces, so read after the last ')'.
            let after = &stat[stat.rfind(')')? + 2..];
            let ppid = after.split(' ').nth(1)?.parse().ok()?;
            Some((pid, ppid))
        })
        .collect()
}

/// Every process below `root`.
fn descendants(root: u32) -> HashSet<u32> {
    let table = processes();
    let mut found = HashSet::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid) in &table {
            if ppid == parent && found.insert(pid) {
                frontier.push(pid);
            }
        }
    }
    found
}

fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z "))
}

fn healthy(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    if stream.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").is_err() {
        return false;
    }
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer.starts_with("HTTP/1.1 200")
}

#[test]
#[ignore = "needs the engine and assistant host; the wave runs it in the image"]
fn a_killed_cutroom_leaves_no_children() {
    let port = 5799;
    let mut cutroom = Command::new(env!("CARGO_BIN_EXE_cutroom"))
        .arg("serve")
        .env("CUTROOM_BIND", format!("127.0.0.1:{port}"))
        .env("CUTROOM_ENGINE_PORT", "0")
        .stdin(Stdio::null())
        .spawn()
        .expect("start cutroom");
    let started = Instant::now();
    while !healthy(port) {
        assert!(started.elapsed() < Duration::from_secs(240), "cutroom did not become healthy");
        std::thread::sleep(Duration::from_secs(1));
    }
    // Give the assistant host time to connect and start.
    std::thread::sleep(Duration::from_secs(20));
    let children = descendants(cutroom.id());
    assert!(!children.is_empty(), "the engine should be running under cutroom");

    cutroom.kill().expect("SIGKILL");
    cutroom.wait().expect("reap");
    let killed = Instant::now();
    loop {
        let left: Vec<u32> = children.iter().copied().filter(|&pid| alive(pid)).collect();
        if left.is_empty() {
            break;
        }
        assert!(killed.elapsed() < Duration::from_secs(60), "still running after cutroom died: {left:?}");
        std::thread::sleep(Duration::from_secs(1));
    }
}
