//! `cutroom transcribe` for a named client of the audio engine, as Scarlet runs it and stops it: with `SIGKILL`.
#![cfg(unix)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use cutroom_engine::transcribe::AdapterConfig;
use cutroom_suite::audio::EngineConfig;
use cutroom_suite::audio::fixtures::{FakeEngine, Reply};
use cutroom_suite::audio::proto::{JobResult, Segment, Word, job_event::Kind};

/// Starts the adapter on a 5-byte "WAV" for the engine `fake`.
#[cfg(test)]
fn transcribe(dir: &Path, fake: &FakeEngine) -> Child {
    let named = EngineConfig { client: Some("opencutroom".into()), ..fake.config() };
    let config = AdapterConfig { url: named.http_url.clone(), key: None, model: None, named: Some(named) };
    std::fs::write(dir.join("config.json"), serde_json::to_vec(&config).unwrap()).unwrap();
    std::fs::write(dir.join("in.wav"), "sound").unwrap();
    Command::new(env!("CARGO_BIN_EXE_cutroom"))
        .env_clear()
        .arg("-m")
        .arg(dir.join("config.json"))
        .arg("-f")
        .arg(dir.join("in.wav"))
        .args(["-ojf", "-np", "-pp", "-l", "en", "-t", "4", "-mc", "0", "-of"])
        .arg(dir.join("out"))
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Waits up to 20 s for `done`.
#[cfg(test)]
async fn until(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..400 {
        if done() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn the_words_of_a_job_are_written_for_scarlet() {
    let fake = FakeEngine::start(&["jobs.asr"]).unwrap();
    let words = vec![Word { word: " Hello".into(), start_s: 0.5, end_s: 1.0, probability: 0.9 }];
    let segments = vec![Segment { text: " Hello".into(), start_s: 0.5, end_s: 1.0, words }];
    let result = JobResult { language: "en".into(), segments, ..JobResult::default() };
    fake.answer([Reply::Events(vec![Kind::Result(Box::new(result))])]);
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = transcribe(dir.path(), &fake);
    let mut status = None;
    assert!(
        until(|| {
            status = adapter.try_wait().unwrap();
            status.is_some()
        })
        .await,
        "the adapter does not end"
    );
    assert!(status.unwrap().success());
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("out.json")).unwrap()).unwrap();
    assert_eq!(written["transcription"][0]["tokens"][0]["offsets"]["from"], 500);
    assert_eq!(fake.calls()[0].sound.as_deref(), Some(&b"sound"[..]));
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_adapter_that_is_killed_still_cancels_its_job_and_removes_the_sound() {
    let fake = FakeEngine::start(&["jobs.asr"]).unwrap();
    fake.answer([Reply::Silence]);
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = transcribe(dir.path(), &fake);
    assert!(until(|| fake.methods() == ["Submit"]).await, "{:?}", fake.methods());
    assert_eq!(fake.shared_files().unwrap(), 1);
    adapter.kill().unwrap();
    adapter.wait().unwrap();
    assert!(until(|| fake.methods() == ["Submit", "Cancel"]).await, "{:?}", fake.methods());
    assert!(until(|| fake.shared_files().unwrap() == 0).await, "the sound is still there");
}
