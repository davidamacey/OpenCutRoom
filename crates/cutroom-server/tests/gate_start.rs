//! `cutroom serve` refuses to start on a home gate secret it cannot rely on, and says so without printing it.

use std::fs::File;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "0123456789012345678901234567890x";

/// `cutroom serve` with a password and `secret_file` as the gate's, and nothing else of this environment.
#[cfg(test)]
fn serve(dir: &Path, secret_file: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cutroom"));
    command
        .arg("serve")
        .env_clear()
        .env("NO_COLOR", "1")
        .env("CUTROOM_PASSWORD", "correct horse battery")
        .env("CUTROOM_DATA", dir.join("data"))
        .env("CUTROOM_BIND", "127.0.0.1:0")
        .env("CUTROOM_AGENT", "off")
        .env("CUTROOM_GATE_SECRET_FILE", secret_file)
        .stdin(Stdio::null());
    command
}

/// Runs `command` and returns what it logged. Fails if it is still running after 30 s.
#[cfg(test)]
fn refused_start(mut command: Command) -> String {
    let mut cutroom = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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
    assert!(status.is_some_and(|s| !s.success()), "cutroom started: {command:?}");
    let mut log = String::new();
    cutroom.stdout.take().unwrap().read_to_string(&mut log).unwrap();
    cutroom.stderr.take().unwrap().read_to_string(&mut log).unwrap();
    log
}

/// `GET /auth/session` from this computer, or nothing while the server is not listening.
#[cfg(test)]
fn session(port: u16, headers: &str) -> Option<String> {
    call(port, "GET /auth/session", headers)
}

/// The answer to `request` (method and path), or nothing while the server is not listening.
#[cfg(test)]
fn call(port: u16, request: &str, headers: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let request =
        format!("{request} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    Some(answer)
}

#[test]
fn the_served_app_admits_the_gate_and_logs_the_peer_it_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gate_secret");
    std::fs::write(&file, format!("{SECRET}\n")).unwrap();
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let log_file = dir.path().join("log");
    let mut cutroom = serve(dir.path(), &file)
        .env("CUTROOM_BIND", format!("127.0.0.1:{port}"))
        .env("CUTROOM_GATE_LOGOUT_URL", "https://auth.example.org/logout")
        .stdout(File::create(&log_file).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut unproven = None;
    while unproven.is_none() && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
        unproven = session(port, "Remote-User: person\r\n");
    }
    let gate_headers = format!("Remote-User: person\r\nX-Gate-Secret: {SECRET}\r\n");
    let admitted = session(port, &gate_headers);
    let signed_out = call(port, "POST /auth/logout", &gate_headers);
    cutroom.kill().unwrap();
    cutroom.wait().unwrap();
    let log = std::fs::read_to_string(log_file).unwrap();
    assert!(unproven.is_some_and(|a| a.contains("\"signed_in\":false")), "{log}");
    assert!(admitted.is_some_and(|a| a.contains("\"signed_in\":true")), "{log}");
    assert!(log.contains("peer=Some(127.0.0.1)"), "{log}");
    assert!(signed_out.is_some_and(|a| a.contains(r#"{"redirect":"https://auth.example.org/logout"}"#)), "{log}");
    assert!(!log.contains(SECRET), "{log}");
}

#[test]
fn a_short_gate_secret_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gate_secret");
    // 31 characters is one short.
    for content in [&SECRET[..31], "                                        \n\n"] {
        std::fs::write(&file, content).unwrap();
        let log = refused_start(serve(dir.path(), &file));
        assert!(log.contains("CUTROOM_GATE_SECRET_FILE must hold at least 32 characters"), "{log}");
        assert!(!log.contains(&SECRET[..31]), "{log}");
    }
}

#[test]
fn a_missing_gate_secret_file_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    for unreadable in [dir.path().join("absent"), dir.path().to_path_buf()] {
        let log = refused_start(serve(dir.path(), &unreadable));
        assert!(log.contains("CUTROOM_GATE_SECRET_FILE could not be read"), "{log}");
    }
}

#[test]
fn a_sign_out_page_that_is_not_https_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gate_secret");
    std::fs::write(&file, SECRET).unwrap();
    let mut command = serve(dir.path(), &file);
    command.env("CUTROOM_GATE_LOGOUT_URL", "http://auth.example.org/logout");
    let log = refused_start(command);
    assert!(log.contains("CUTROOM_GATE_LOGOUT_URL must be an https address"), "{log}");
}

#[test]
fn a_gate_without_a_password_refuses_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gate_secret");
    std::fs::write(&file, SECRET).unwrap();
    let mut command = serve(dir.path(), &file);
    command.env_remove("CUTROOM_PASSWORD").env("CUTROOM_ACCESS_TOKEN", "desktop-token");
    let log = refused_start(command);
    assert!(log.contains("CUTROOM_GATE_SECRET_FILE needs CUTROOM_PASSWORD"), "{log}");
}
