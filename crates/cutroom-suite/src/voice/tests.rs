//! Contract tests of the voice clients and jobs against recorded answer shapes (the contract notes the module was
//! written from).

use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::provider::Progress;
use super::{
    AudioProvider, Capabilities, Capability, EngineAudio, OpenSpeakers, ProjectEngineAddress, Secret, Separation,
    SpeakersConfig, Speech, Voice, VoiceConfig, VoiceError, VoiceJob, VoiceLicence, Words, run_with,
};
use crate::audio::fixtures::{FakeEngine, Reply};
use crate::audio::{EngineConfig, Share};

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

async fn get(server: &MockServer, at: &str, body: Value) {
    Mock::given(method("GET")).and(path(at)).respond_with(ok(body)).mount(server).await;
}

fn silent() -> Progress<'static> {
    &|_, _| {}
}

fn speakers(server: &MockServer) -> OpenSpeakers {
    OpenSpeakers::new(SpeakersConfig { url: server.uri(), key: Secret::new("k") })
        .unwrap()
        .with_poll(Duration::from_millis(5))
}

fn speech() -> Speech {
    Speech { model: "kokoro".into(), voice: "af_heart".into(), text: "Hello".into(), language: None, speed: None }
}

#[tokio::test]
async fn voices_are_each_usable_models_built_ins_and_the_saved_ones_that_fit() {
    let server = MockServer::start().await;
    get(
        &server,
        "/api/models",
        json!([
            { "id": "kokoro", "name": "Kokoro", "enabled": true, "status": "available", "max_text_chars": 20000 },
            { "id": "qwen3", "name": "Qwen3", "enabled": true, "status": "loaded", "max_text_chars": 600 },
            { "id": "orpheus", "name": "Orpheus", "enabled": true, "status": "offline" },
            { "id": "dia", "name": "Dia", "enabled": false, "status": "available" },
        ]),
    )
    .await;
    let builtin = json!([{ "id": "af_heart", "name": "Heart", "language": "en", "model_id": "kokoro" }]);
    get(&server, "/api/voices/builtin/kokoro", builtin).await;
    get(&server, "/api/voices/builtin/qwen3", json!([])).await;
    get(
        &server,
        "/api/voices",
        json!({ "total": 2, "voices": [
            { "id": "u1", "name": "Gran", "model_id": "orpheus", "works_with": ["orpheus", "qwen3"] },
            { "id": "u2", "name": "Old", "model_id": "orpheus", "works_with": ["orpheus"] },
        ]}),
    )
    .await;

    let voices = speakers(&server).voices().await.unwrap();
    let listed: Vec<_> = voices.iter().map(|v| (v.model.as_str(), v.id.as_str(), v.saved, v.max_chars)).collect();
    assert_eq!(listed, [("kokoro", "af_heart", false, 4096), ("qwen3", "u1", true, 600)]);
}

#[tokio::test]
async fn a_voice_carries_its_models_licence() {
    let server = MockServer::start().await;
    let model = |id: &str, license: Value| json!({ "id": id, "name": id, "enabled": true, "status": "available", "license": license });
    let models = [
        model("f5-tts", json!("CC-BY-NC-4.0")),
        model("fish-speech-s2", json!("FISH_AUDIO_RESEARCH")),
        model("kokoro", json!("Apache-2.0")),
        model("new", json!("Own\nterms")),
        model("old", Value::Null),
    ];
    get(&server, "/api/models", json!(models)).await;
    for id in ["f5-tts", "fish-speech-s2", "kokoro", "new", "old"] {
        get(&server, &format!("/api/voices/builtin/{id}"), json!([{ "id": "v", "name": "V" }])).await;
    }
    get(&server, "/api/voices", json!({ "voices": [] })).await;

    let voices = serde_json::to_value(speakers(&server).voices().await.unwrap()).unwrap();
    let licence = |at: usize| voices[at]["licence"].clone();
    let by_nc = "https://creativecommons.org/licenses/by-nc/4.0/";
    assert_eq!(licence(0), json!({ "id": "CC-BY-NC-4.0", "url": by_nc, "non_commercial": true, "credit": null }));
    assert_eq!(licence(1)["id"], "Fish Audio Research License");
    assert_eq!(licence(1)["non_commercial"], true);
    assert_eq!(licence(1)["credit"], "Built with Fish Audio");
    assert_eq!(licence(2)["non_commercial"], false);
    assert_eq!(licence(3), json!({ "id": "Own terms", "url": null, "non_commercial": false, "credit": null }));
    assert_eq!(licence(4), Value::Null);
}

#[tokio::test]
async fn speech_is_a_job_that_is_polled_and_then_downloaded() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/tts/generate"))
        .and(header("authorization", "Bearer k"))
        .and(body_partial_json(
            json!({ "model_id": "kokoro", "voice_id": "af_heart", "text": "Hello", "output_format": "wav" }),
        ))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "job_id": "j1", "status": "pending" })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/tts/jobs/j1"))
        .respond_with(ok(json!({ "id": "j1", "status": "running" })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    get(&server, "/api/tts/jobs/j1", json!({ "id": "j1", "status": "complete" })).await;
    Mock::given(method("GET"))
        .and(path("/api/tts/jobs/j1/audio"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"RIFF".to_vec()))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.wav");
    speakers(&server).synthesize(&speech(), &out, silent(), &CancellationToken::new()).await.unwrap();
    assert_eq!(std::fs::read(out).unwrap(), b"RIFF");
}

#[tokio::test]
async fn one_unanswered_poll_does_not_end_the_speech_job() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/tts/generate"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "job_id": "j1", "status": "pending" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/tts/jobs/j1"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(2)
        .expect(2)
        .mount(&server)
        .await;
    get(&server, "/api/tts/jobs/j1", json!({ "id": "j1", "status": "complete" })).await;
    Mock::given(method("GET"))
        .and(path("/api/tts/jobs/j1/audio"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"RIFF".to_vec()))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.wav");
    speakers(&server).synthesize(&speech(), &out, silent(), &CancellationToken::new()).await.unwrap();
    assert_eq!(std::fs::read(out).unwrap(), b"RIFF");
}

#[tokio::test]
async fn a_failed_speech_job_says_why_and_a_cancelled_one_is_cancelled_there() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "job_id": "j1", "status": "pending" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ok(json!({ "status": "failed", "error_message": "Unknown voice" })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/tts/jobs/j1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(2)
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.wav");
    let failed = speakers(&server).synthesize(&speech(), &out, silent(), &CancellationToken::new()).await;
    assert_eq!(failed.unwrap_err().to_string(), "OpenSpeakers: Unknown voice");

    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancelled = speakers(&server).synthesize(&speech(), &out, silent(), &cancel).await;
    assert!(matches!(cancelled, Err(VoiceError::Cancelled)));
}

fn engine_config(url: &str) -> EngineConfig {
    EngineConfig {
        http_url: url.into(),
        grpc_url: None,
        client: None,
        key: Some(cutroom_core::Secret::new("s")),
        secret_file: None,
        share: Some(Share { local: PathBuf::from("/nonexistent"), engine: "/scratch/x".into() }),
    }
}

#[test]
fn the_grpc_address_is_the_transcription_hosts_port_8711() {
    assert_eq!(engine_config("http://ot-engine:8710").grpc().unwrap(), "http://ot-engine:8711");
    let mut set = engine_config("http://ot-engine:8710");
    set.grpc_url = Some("http://other:9000/".into());
    assert_eq!(set.grpc().unwrap(), "http://other:9000");
    assert!(engine_config("file:///etc").grpc().is_err());
}

#[tokio::test]
async fn the_engine_offers_what_its_health_lists() {
    let server = MockServer::start().await;
    get(&server, "/healthz", json!({ "status": "ok", "features": ["media.wav", "media.denoise"] })).await;
    // An engine from before `Capacity`.
    let fake = FakeEngine::start(&[]).unwrap();
    fake.script().capacity = false;
    let config = EngineConfig { http_url: server.uri(), ..fake.config() };
    let engine = EngineAudio::new(config).unwrap();
    let (clean, separate) = engine.capabilities().await;
    assert!(clean.ready);
    assert!(!separate.ready && separate.reason.unwrap().contains("separation"));
    let dir = tempfile::tempdir().unwrap();
    let dog = Separation { prompt: "dog", preset: None, seed: None };
    let asked =
        engine.separate(dir.path(), &dog, &dir.path().join("o"), None, silent(), &CancellationToken::new()).await;
    assert!(matches!(asked, Err(VoiceError::Unavailable(_))), "{asked:?}");
    assert!(fake.calls().is_empty());
}

/// A provider that answers with fixed bytes and records what it was given.
#[derive(Default)]
struct Fake(Mutex<Vec<String>>);

impl AudioProvider for Fake {
    fn capabilities(&self) -> impl Future<Output = Capabilities> + Send {
        ready(Capabilities { clean: Capability::yes(), separate: Capability::yes(), narrate: Capability::yes() })
    }

    async fn clean(
        &self,
        input: &Path,
        strength: Option<f32>,
        out: &Path,
        _: Progress<'_>,
        _: &CancellationToken,
    ) -> Result<(), VoiceError> {
        let heard = String::from_utf8_lossy(&tokio::fs::read(input).await?).into_owned();
        self.0.lock().unwrap().push(format!("clean {heard} {strength:?}"));
        Ok(tokio::fs::write(out, "cleaned").await?)
    }

    async fn separate(
        &self,
        _: &Path,
        what: &Separation<'_>,
        sound: &Path,
        rest: Option<&Path>,
        _: Progress<'_>,
        _: &CancellationToken,
    ) -> Result<u64, VoiceError> {
        self.0.lock().unwrap().push(format!("separate {}", what.prompt));
        tokio::fs::write(sound, "sound").await?;
        if let Some(rest) = rest {
            tokio::fs::write(rest, "rest").await?;
        }
        Ok(0)
    }

    fn voices(&self) -> impl Future<Output = Result<Vec<Voice>, VoiceError>> + Send {
        ready(Ok(Vec::new()))
    }

    fn licence(&self, model: &str) -> impl Future<Output = Result<Option<VoiceLicence>, VoiceError>> + Send {
        ready(Ok(VoiceLicence::named(if model == "f5-tts" { "CC-BY-NC-4.0" } else { "MIT" })))
    }

    async fn narrate(
        &self,
        speech: &Speech,
        out: &Path,
        _: Progress<'_>,
        _: &CancellationToken,
    ) -> Result<(), VoiceError> {
        self.0.lock().unwrap().push(format!("narrate {}", speech.text));
        Ok(tokio::fs::write(out, "spoken").await?)
    }
}

/// An `ffmpeg` that writes `window` to its last argument.
fn fake_ffmpeg(dir: &Path) -> PathBuf {
    let program = dir.join("ffmpeg");
    cutroom_core::fixtures::write_program(&program, "#!/bin/sh\nfor last; do :; done\nprintf window > \"$last\"\n")
        .unwrap();
    program
}

fn config(data: &Path, engine: &MockServer) -> VoiceConfig {
    VoiceConfig {
        data_dir: data.to_owned(),
        ffmpeg: fake_ffmpeg(data),
        project_engine: Some(ProjectEngineAddress { base_url: engine.uri(), token: Secret::new("t").unwrap() }),
        audio_engine: None,
        speakers: None,
    }
}

fn timeline() -> Value {
    json!({ "timeline": { "tracks": [{ "id": "v1", "kind": "video", "name": "Video", "clips": [
        { "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 0.0, "sourceIn": 1.0, "sourceOut": 3.0 }
    ]}]}})
}

async fn engine_with_clip() -> MockServer {
    let server = MockServer::start().await;
    get(&server, "/api/projects/p1/timeline", timeline()).await;
    for (id, name) in [("m1", "beach.mov"), ("m2", "new.wav")] {
        Mock::given(method("GET"))
            .and(path("/api/projects/p1/media"))
            .and(query_param("mediaId", id))
            .respond_with(ok(json!({ "media": [
                { "id": id, "name": name, "kind": "video", "hasAudio": true, "status": "ready", "duration": 2.0 }
            ]})))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/api/media/m1/file"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"movie".to_vec()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/projects/p1/media"))
        .and(header("authorization", "Bearer t"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "media": { "id": "m2" } })))
        .expect(1)
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn cleaning_a_clip_imports_the_new_sound_and_proposes_it_for_review() {
    let server = engine_with_clip().await;
    Mock::given(method("POST"))
        .and(path("/api/projects/p1/changes"))
        .and(body_partial_json(json!({ "description": "Clean the sound of beach.mov" })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "change": { "id": "ch1" } })))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let fake = Fake::default();
    let job = VoiceJob::Clean { project_id: "p1".into(), clip_id: "c1".into(), strength: Some(0.5), branch: None };
    let result = run_with(&fake, &config(data.path(), &server), &job, &CancellationToken::new(), silent()).await;
    assert_eq!(result.unwrap(), json!({ "media_id": "m2", "change_id": "ch1" }));
    assert_eq!(*fake.0.lock().unwrap(), ["clean window Some(0.5)"]);
    let left = std::fs::read_dir(data.path().join("voice/work")).unwrap().count();
    assert_eq!(left, 0, "the job's files are removed");
}

#[tokio::test]
async fn a_narration_says_its_voices_licence() {
    let server = engine_with_clip().await;
    let change = json!({ "change": { "id": "ch1" } });
    Mock::given(method("POST"))
        .and(path("/api/projects/p1/changes"))
        .respond_with(ResponseTemplate::new(201).set_body_json(change))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let words =
        Words { model: "f5-tts".into(), voice: "v".into(), text: "Summer.".into(), language: None, speed: None };
    let job = VoiceJob::Narrate { project_id: "p1".into(), words, at: 0.0, branch: None };
    let result =
        run_with(&Fake::default(), &config(data.path(), &server), &job, &CancellationToken::new(), silent()).await;
    let result = result.unwrap();
    assert_eq!(result["change_id"], "ch1");
    assert_eq!(result["licence"]["id"], "CC-BY-NC-4.0");
    assert_eq!(result["licence"]["non_commercial"], true);
}

#[tokio::test]
async fn a_change_the_engine_could_not_apply_fails_the_job() {
    let server = engine_with_clip().await;
    Mock::given(method("POST"))
        .and(path("/api/projects/p1/changes"))
        .respond_with(ok(json!({ "change": { "id": "ch1" }, "notApplied": { "reason": "The clip is gone." } })))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let job = VoiceJob::Separate {
        project_id: "p1".into(),
        clip_id: "c1".into(),
        prompt: "wind".into(),
        keep: super::Keep::Rest,
        preset: None,
        seed: None,
        branch: None,
    };
    let result =
        run_with(&Fake::default(), &config(data.path(), &server), &job, &CancellationToken::new(), silent()).await;
    assert_eq!(result.unwrap_err().to_string(), "The editing engine: The clip is gone.");
}

#[tokio::test]
async fn a_separation_sends_the_chosen_seed_and_preset_and_keeps_the_seed_that_ran() {
    for (asked, preset, sent, ran) in [
        (json!({ "seed": u64::MAX, "preset": "best" }), "best", Some(u64::MAX), "18446744073709551615"),
        (json!({}), "", None, "4242"),
    ] {
        let server = engine_with_clip().await;
        Mock::given(method("POST"))
            .and(path("/api/projects/p1/changes"))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "change": { "id": "ch1" } })))
            .mount(&server)
            .await;
        let engine = FakeEngine::start(&["media.separate"]).unwrap();
        engine.answer([Reply::File(b"wind".to_vec())]);
        let data = tempfile::tempdir().unwrap();
        let config = VoiceConfig { audio_engine: Some(engine.config()), ..config(data.path(), &server) };
        let mut stored = json!({ "operation": "separate", "project_id": "p1", "clip_id": "c1", "prompt": "wind" });
        stored.as_object_mut().unwrap().extend(asked.as_object().unwrap().clone());
        let job: VoiceJob = serde_json::from_value(stored).unwrap();

        let result = super::run_voice_job(&config, &job, &CancellationToken::new(), silent()).await.unwrap();

        let calls = engine.calls();
        let request = calls[0].separate.as_ref().unwrap();
        assert_eq!((request.seed, request.preset.as_str()), (sent, preset));
        assert_eq!(result, json!({ "media_id": "m2", "change_id": "ch1", "seed": ran }));
    }
}

#[tokio::test]
async fn a_job_reads_and_changes_the_mix_it_was_asked_for() {
    let server = engine_with_clip().await;
    // The clip is only on the 9:16 mix; the project's open mix has moved on to another cut.
    let elsewhere = json!({ "timeline": { "tracks": [] } });
    Mock::given(method("GET"))
        .and(path("/api/projects/p1/timeline"))
        .and(query_param("version", "head"))
        .respond_with(ok(elsewhere))
        .with_priority(1)
        .mount(&server)
        .await;
    let mixes = json!({ "branches": [{ "name": "main", "head": "v1" }, { "name": "Promo 9:16", "head": "v9" }] });
    get(&server, "/api/projects/p1/branches", mixes).await;
    Mock::given(method("POST"))
        .and(path("/api/projects/p1/changes"))
        .and(body_partial_json(json!({ "branch": "Promo 9:16" })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "change": { "id": "ch1" } })))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let run = async |branch: &str| {
        let stored = json!({ "operation": "clean", "project_id": "p1", "clip_id": "c1", "branch": branch });
        let job: VoiceJob = serde_json::from_value(stored).unwrap();
        let config = config(data.path(), &server);
        run_with(&Fake::default(), &config, &job, &CancellationToken::new(), silent()).await
    };
    assert_eq!(run("Promo 9:16").await.unwrap()["change_id"], "ch1");
    let read = server.received_requests().await.unwrap();
    assert!(read.iter().any(|r| r.url.path().ends_with("/timeline") && r.url.query() == Some("version=v9")));

    let gone = run("Deleted").await.unwrap_err();
    assert!(matches!(&gone, VoiceError::NotFound(m) if m.contains("mix")), "{gone:?}");
}

#[test]
fn jobs_are_bounded_and_keep_their_shape_as_stored_input() {
    let words = |text: &str| Words {
        model: "kokoro".into(),
        voice: "af_heart".into(),
        text: text.into(),
        language: None,
        speed: None,
    };
    let job = VoiceJob::Narrate { project_id: "p1".into(), words: words("Hi"), at: 1.5, branch: None };
    let stored = serde_json::to_value(&job).unwrap();
    assert_eq!(stored["operation"], "narrate");
    assert_eq!(serde_json::from_value::<VoiceJob>(stored).unwrap(), job);
    assert!(job.validate().is_ok());
    let long = "x".repeat(201);
    for bad in [
        VoiceJob::Narrate { project_id: "p1".into(), words: words("  "), at: 0.0, branch: None },
        VoiceJob::Narrate { project_id: "../p".into(), words: words("Hi"), at: 0.0, branch: None },
        VoiceJob::Narrate { project_id: "p1".into(), words: words("Hi"), at: -1.0, branch: None },
        VoiceJob::Preview { words: words(&long) },
        VoiceJob::Clean { project_id: "p1".into(), clip_id: "c".into(), strength: Some(2.0), branch: None },
    ] {
        assert!(bad.validate().is_err(), "{bad:?}");
    }
}

/// The server runs the job on its runtime's worker threads.
#[expect(dead_code, reason = "compiled, never run")]
fn the_job_can_run_on_any_thread(config: &VoiceConfig, job: &VoiceJob, cancel: &CancellationToken) {
    fn send<T: Send>(_: T) {}
    send(super::run_voice_job(config, job, cancel, silent()));
}
