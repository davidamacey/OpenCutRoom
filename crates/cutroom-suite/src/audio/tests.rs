//! The engine's client against a fake engine on loopback.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use prost::Message as _;
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tonic::Code;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::fixtures::{FakeEngine, Refusal, Reply, turns};
use super::proto::{
    AsrFamily, Cancelled, DiarizeRecord, ErrorAction, ErrorCode, ErrorReason, JobError, JobResult, Priority,
    ResultChunk, job_event::Kind,
};
use super::*;
use crate::voice::extract::Heard;

const SPEAKERS: [&str; 2] = ["jobs.diarize", "jobs.collect"];

fn silent() -> Progress<'static> {
    &|_, _| {}
}

fn never() -> CancellationToken {
    CancellationToken::new()
}

/// A recording, and an `ffmpeg` that writes `speech` to its last argument and a line to `runs`.
struct Tape {
    dir: tempfile::TempDir,
    ffmpeg: PathBuf,
}

impl Tape {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ffmpeg = dir.path().join("ffmpeg");
        let runs = dir.path().join("runs");
        let script =
            format!("#!/bin/sh\nfor last; do :; done\nprintf speech > \"$last\"\necho run >> '{}'\n", runs.display());
        cutroom_core::fixtures::write_program(&ffmpeg, &script).unwrap();
        std::fs::write(dir.path().join("tape.mov"), "movie").unwrap();
        Self { dir, ffmpeg }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    async fn speakers(&self, config: &EngineConfig, cancel: &CancellationToken) -> Result<Vec<Turn>, EngineError> {
        let (file, work_dir) = (self.path("tape.mov"), self.path("work"));
        let recording = Recording { ffmpeg: &self.ffmpeg, file: &file, heard: Heard::One(0), work_dir: &work_dir };
        let engine = Engine::connect(config).await?;
        engine.require(Ability::Speakers)?;
        Ok(engine.listen(recording, None, silent(), cancel).await?.turns.unwrap_or_default())
    }

    async fn denoise(&self, fake: &FakeEngine, cancel: &CancellationToken) -> Result<Vec<u8>, EngineError> {
        let engine = Engine::connect(&fake.config()).await?;
        let out = self.path("out.wav");
        engine.denoise(&self.path("tape.mov"), None, &out, silent(), cancel).await?;
        Ok(std::fs::read(out)?)
    }
}

fn reason(state: &ServiceState, name: &str) -> Option<String> {
    state.abilities.iter().find(|ability| ability.name == name).unwrap().reason.clone()
}

fn job_error(retryable: bool, retry_after_ms: u64, reason: ErrorReason) -> Kind {
    let code = ErrorCode::ResourceExhausted.into();
    Kind::Error(JobError { code, retryable, message: "no".into(), retry_after_ms, reason: reason.into(), action: 0 })
}

/// As an engine of contract 1.23 ends a job.
fn job_refusal(code: ErrorCode, reason: ErrorReason, action: ErrorAction, retry_after_ms: u64) -> Kind {
    Kind::Error(JobError {
        code: code.into(),
        retryable: action != ErrorAction::Final,
        message: "internal detail".into(),
        retry_after_ms,
        reason: reason.into(),
        action: action.into(),
    })
}

/// As an engine of contract 1.23 refuses a call.
fn refusal(code: Code, reason: ErrorReason, action: ErrorAction, wait: Duration) -> Refusal {
    Refusal { action: Some(action.as_str_name().into()), ..old_refusal(code, reason, wait) }
}

/// The same from an engine that does not name an action.
fn old_refusal(code: Code, reason: ErrorReason, wait: Duration) -> Refusal {
    Refusal { code, reason: reason.as_str_name().into(), action: None, wait }
}

/// The card is full for this long.
fn full(wait: Duration) -> Refusal {
    old_refusal(Code::ResourceExhausted, ErrorReason::DeviceBytes, wait)
}

/// Cancels once the fake has taken a call of `method`.
async fn cancel_after(fake: &FakeEngine, method: &str, cancel: &CancellationToken) {
    while !fake.methods().contains(&method) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    cancel.cancel();
}

#[test]
fn the_copied_contract_is_the_one_the_pin_names() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("proto");
    let pin = std::fs::read_to_string(folder.join("engine.pin")).unwrap();
    let files: Vec<_> = pin.lines().filter_map(|line| line.split_once("  ")).collect();
    assert_eq!(files.len(), 2, "{files:?}");
    for (sum, file) in files {
        let digest = Sha256::digest(std::fs::read(folder.join(file)).unwrap());
        let hex = digest.iter().fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
        assert_eq!(sum, hex, "{file}");
    }
}

#[tokio::test]
async fn what_is_missing_has_its_reason_and_is_never_asked_for() {
    let fake = FakeEngine::start(&["jobs.asr", "media.loudness"]).unwrap();
    let off = [("noise_removal", "off", "not_installed"), ("separation", "off", "licence"), ("events", "off", "new")];
    fake.script().off = off.map(|(name, state, why)| (name.into(), state.into(), why.into())).to_vec();
    fake.script().off.push(("speakers".into(), "on after restart".into(), String::new()));
    let state = check(Some(&fake.config())).await;
    assert!(state.reached && state.key_accepted == Some(true));
    assert_eq!(state.version.as_deref(), Some("0.8.0"));
    assert_eq!(state.abilities.len(), Ability::ALL.len());
    for (name, expected) in [
        ("words", None),
        ("loudness", None),
        ("clean", Some("This audio engine does not offer noise removal: its model is not installed.")),
        (
            "separate",
            Some("This audio engine does not offer sound separation: the licence of its model is not accepted yet."),
        ),
        (
            "speakers",
            Some("This audio engine does not offer speaker recognition: it starts after the engine is restarted."),
        ),
        ("events", Some("This audio engine does not offer sound events: it says \"new\".")),
        ("emotion", Some("This audio engine does not offer the emotion of a voice.")),
    ] {
        assert_eq!(reason(&state, name).as_deref(), expected, "{name}");
    }

    let tape = Tape::new();
    let cleaned = tape.denoise(&fake, &never()).await;
    assert!(matches!(&cleaned, Err(EngineError::Missing(why)) if why.contains("not installed")), "{cleaned:?}");
    let heard = tape.speakers(&fake.config(), &never()).await;
    assert!(matches!(heard, Err(EngineError::Missing(_))), "{heard:?}");
    assert_eq!(fake.methods(), [""; 0]);
}

#[tokio::test]
async fn without_an_address_or_with_a_wrong_key_nothing_is_ready() {
    let state = check(None).await;
    assert!(!state.reached && state.abilities.iter().all(|ability| !ability.ready));
    assert!(reason(&state, "words").unwrap().contains("not set up"));

    let fake = FakeEngine::start(&["jobs.asr"]).unwrap();
    fake.script().secret = Some("other".into());
    let state = check(Some(&fake.config())).await;
    assert!(state.reached);
    assert_eq!(state.key_accepted, Some(false));
    assert_eq!(reason(&state, "words").as_deref(), Some("The audio engine refused the key."));

    fake.script().secret = None;
    fake.script().major = 2;
    let state = check(Some(&fake.config())).await;
    assert!(reason(&state, "words").unwrap().contains("version 2"), "{state:?}");
}

#[tokio::test]
async fn an_engine_that_answers_over_http_alone_still_transcribes_and_hears_speakers() {
    let server = MockServer::start().await;
    let health = serde_json::json!({ "features": ["jobs.asr", "jobs.diarize", "media.denoise"] });
    let answer = ResponseTemplate::new(200).set_body_json(health);
    Mock::given(method("GET")).and(path("/healthz")).respond_with(answer).mount(&server).await;
    let fake = FakeEngine::start(&[]).unwrap();
    // Port 1 refuses the connection.
    let config = EngineConfig { http_url: server.uri(), grpc_url: Some("http://127.0.0.1:1".into()), ..fake.config() };
    let state = check(Some(&config)).await;
    assert_eq!((reason(&state, "words"), reason(&state, "speakers")), (None, None));
    assert_eq!(reason(&state, "clean").as_deref(), Some("The audio engine's gRPC address does not answer."));

    let named = EngineConfig { client: Some("opencutroom".into()), ..config };
    let state = check(Some(&named)).await;
    assert_eq!(reason(&state, "words").as_deref(), Some("The audio engine's gRPC address does not answer."));
}

#[tokio::test]
async fn a_busy_answer_is_asked_again_after_the_time_it_names() {
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    fake.answer([Reply::Busy(Duration::from_millis(300)), Reply::File(b"cleaned".to_vec())]);
    let start = Instant::now();
    assert_eq!(Tape::new().denoise(&fake, &never()).await.unwrap(), b"cleaned");
    assert!(start.elapsed() >= Duration::from_millis(300), "{:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
    assert_eq!(fake.methods(), ["Denoise", "Denoise"]);
    let call = &fake.calls()[0];
    assert_eq!(call.sound.as_deref(), Some(&b"movie"[..]));
    assert_eq!(call.authorization.as_deref(), Some("Bearer s"));
    assert_eq!(call.priority, i32::from(Priority::Interactive));
}

/// Before contract 1.23, noise removal began its answer before it had the memory for its model.
#[tokio::test]
async fn a_file_that_is_interrupted_by_a_busy_engine_is_made_again_from_the_start() {
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let wait = Duration::from_millis(50);
    fake.answer([Reply::Interrupted(full(wait)), Reply::Interrupted(full(wait)), Reply::File(b"cleaned".to_vec())]);
    assert_eq!(Tape::new().denoise(&fake, &never()).await.unwrap(), b"cleaned");
    assert_eq!(fake.methods(), ["Denoise"; 3]);

    fake.answer([Reply::Interrupted(full(Duration::from_secs(7200)))]);
    let asked = tokio::time::timeout(Duration::from_secs(5), async { Tape::new().denoise(&fake, &never()).await });
    assert!(matches!(asked.await, Ok(Err(EngineError::Busy))));
}

#[tokio::test]
async fn an_engine_busy_for_longer_than_the_limit_is_not_waited_for() {
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    fake.answer([Reply::Busy(Duration::from_secs(7200))]);
    let asked = tokio::time::timeout(Duration::from_secs(5), async { Tape::new().denoise(&fake, &never()).await });
    assert!(matches!(asked.await, Ok(Err(EngineError::Busy))));
}

#[tokio::test]
async fn the_shared_sound_is_removed_after_success_failure_and_cancel() {
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let tape = Tape::new();
    fake.answer([Reply::File(b"cleaned".to_vec())]);
    tape.denoise(&fake, &never()).await.unwrap();
    assert_eq!(fake.shared_files().unwrap(), 0, "after success");

    fake.answer([Reply::Refused(Code::InvalidArgument, "cannot be read".into())]);
    let failed = tape.denoise(&fake, &never()).await;
    assert!(matches!(&failed, Err(EngineError::Failed(why)) if why == "cannot be read"), "{failed:?}");
    assert_eq!(fake.shared_files().unwrap(), 0, "after a failure");

    fake.answer([Reply::Silence]);
    let cancel = never();
    let seen = fake.calls().len();
    let watch = async {
        while fake.calls().len() == seen {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(fake.shared_files().unwrap(), 1);
        cancel.cancel();
    };
    let (cancelled, ()) = tokio::join!(tape.denoise(&fake, &cancel), watch);
    assert!(matches!(cancelled, Err(EngineError::Cancelled)));
    assert_eq!(fake.shared_files().unwrap(), 0, "after a cancel");
    assert!(fake.calls().iter().all(|call| call.sound.as_deref() == Some(b"movie")));
}

#[tokio::test]
async fn the_speakers_of_a_whole_recording_come_from_one_job() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    let said = [(7.0, 9.0, "SPEAKER_00"), (0.5, 3.0, "SPEAKER_01"), (3.0, 7.0, "SPEAKER_00"), (9.0, 9.0, "SPEAKER_02")];
    fake.answer([Reply::Events(vec![turns(&said)])]);
    let tape = Tape::new();
    let heard = tape.speakers(&fake.config(), &never()).await.unwrap();
    let turn = |start, end, speaker| Turn { start, end, speaker };
    assert_eq!(heard, [turn(0.5, 3.0, 1), turn(3.0, 7.0, 2), turn(7.0, 9.0, 2)]);
    assert_eq!(fake.methods(), ["Submit", "Collect"]);
    let calls = fake.calls();
    assert_eq!(calls[0].job_id, calls[1].job_id);
    assert_eq!(calls[0].sound.as_deref(), Some(&b"speech"[..]));
    let job = calls[0].submit.clone().unwrap();
    assert_eq!(job.asr.unwrap().family(), AsrFamily::External);
    assert!(job.diarization.unwrap().enabled && job.hold_until_collected);
    assert_eq!(job.source.unwrap().reduced_to_hz, 16_000);
    assert_eq!(job.required_features, SPEAKERS);
    assert_eq!(std::fs::read_to_string(tape.path("runs")).unwrap(), "run\n", "the file is read once");
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn a_lost_connection_finds_the_same_job_again() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    let done = turns(&[(0.0, 1.0, "SPEAKER_00")]);
    // The engine still runs it: the second submit attaches to it.
    fake.answer([Reply::Events(Vec::new()), Reply::Events(vec![done.clone()])]);
    let tape = Tape::new();
    assert_eq!(tape.speakers(&fake.config(), &never()).await.unwrap().len(), 1);
    assert_eq!(fake.methods(), ["Submit", "Get", "Submit", "Collect"]);
    let calls = fake.calls();
    assert!(!calls[0].job_id.is_empty() && calls.iter().all(|call| call.job_id == calls[0].job_id), "{calls:?}");

    // It finished meanwhile: its result is read without another submit.
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    fake.answer([Reply::Events(Vec::new())]);
    fake.script().known = vec![done];
    assert_eq!(tape.speakers(&fake.config(), &never()).await.unwrap().len(), 1);
    assert_eq!(fake.methods(), ["Submit", "Get", "Collect"]);
}

#[tokio::test]
async fn a_failed_job_runs_again_only_when_the_engine_says_so() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    let busy = job_error(true, 200, ErrorReason::NotReady);
    fake.answer([Reply::Events(vec![busy]), Reply::Events(vec![turns(&[])])]);
    let tape = Tape::new();
    let start = Instant::now();
    assert_eq!(tape.speakers(&fake.config(), &never()).await.unwrap(), []);
    assert!(start.elapsed() >= Duration::from_millis(200));
    let calls = fake.calls();
    assert_eq!(fake.methods(), ["Submit", "Submit", "Collect"]);
    assert_eq!(calls[0].job_id, calls[1].job_id);

    for (end, methods) in [
        (job_error(false, 0, ErrorReason::RoomWaitOver), ["Submit", "Cancel"]),
        (Kind::Cancelled(Cancelled {}), ["Submit", "Cancel"]),
    ] {
        let fake = FakeEngine::start(&SPEAKERS).unwrap();
        fake.answer([Reply::Events(vec![end])]);
        assert!(tape.speakers(&fake.config(), &never()).await.is_err());
        assert_eq!(fake.methods(), methods);
        assert_eq!(fake.shared_files().unwrap(), 0);
    }
}

#[tokio::test]
async fn memory_the_card_refused_is_tried_a_few_times_and_then_named() {
    let named = |error: EngineError| {
        let said = error.to_string();
        assert!(matches!(error, EngineError::Failed(_)) && said.contains("graphics card had no memory"), "{said}");
    };
    let limit = Duration::from_secs(10);
    let tape = Tape::new();
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    fake.answer([Reply::Events(vec![job_error(true, 5, ErrorReason::DeviceMemoryRefused)])]);
    let heard = tokio::time::timeout(limit, tape.speakers(&fake.config(), &never())).await.expect("it ends");
    named(heard.unwrap_err());
    assert_eq!(fake.methods(), ["Submit", "Submit", "Submit", "Submit", "Submit", "Cancel"]);

    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let wait = Duration::from_millis(5);
    fake.answer([Reply::Reason(old_refusal(Code::ResourceExhausted, ErrorReason::DeviceMemoryRefused, wait))]);
    let cleaned = tokio::time::timeout(limit, tape.denoise(&fake, &never())).await.expect("it ends");
    named(cleaned.unwrap_err());
    assert_eq!(fake.methods(), ["Denoise"; 5]);
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn a_reason_or_action_of_a_newer_contract_is_a_failure_with_its_name_and_no_other_try() {
    let tape = Tape::new();
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    let error = |reason, action| {
        Kind::Error(JobError {
            code: 4242,
            retryable: true,
            message: "internal detail".into(),
            retry_after_ms: 5,
            reason,
            action,
        })
    };
    let (known, wait) = (ErrorReason::GpuFault.into(), ErrorAction::Wait.into());
    for (reason, action, name) in [(4242, wait, "reason: 4242"), (4242, 0, "reason: 4242"), (known, 77, "action: 77")] {
        fake.answer([Reply::Events(vec![error(reason, action)])]);
        let before = fake.methods().len();
        let heard = tape.speakers(&fake.config(), &never()).await.unwrap_err().to_string();
        assert!(heard.ends_with(&format!("{name}.")), "{heard}");
        assert_eq!(fake.methods()[before..], ["Submit", "Cancel"], "{name}");
    }
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let known = refusal(Code::Unavailable, ErrorReason::Unavailable, ErrorAction::Wait, Duration::from_millis(5));
    let reason = Refusal { reason: "ERROR_REASON_OF_TOMORROW".into(), ..known.clone() };
    let action = Refusal { action: Some("ERROR_ACTION_OF_TOMORROW".into()), ..known };
    for (refusal, name) in [(reason, "reason: ERROR_REASON_OF_TOMORROW"), (action, "action: ERROR_ACTION_OF_TOMORROW")]
    {
        for reply in [Reply::Reason(refusal.clone()), Reply::Interrupted(refusal.clone())] {
            fake.answer([reply]);
            let before = fake.methods().len();
            let cleaned = tape.denoise(&fake, &never()).await.unwrap_err();
            assert!(matches!(&cleaned, EngineError::Failed(why) if why.ends_with(&format!("{name}."))), "{cleaned:?}");
            assert_eq!(fake.methods().len(), before + 1, "{name}");
        }
    }
}

#[tokio::test]
async fn a_job_told_to_wait_spends_no_try() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    // Longer than the tries of lost work.
    let wait = job_refusal(ErrorCode::ResourceExhausted, ErrorReason::DeviceBytes, ErrorAction::Wait, 5);
    let mut replies = vec![Reply::Events(vec![wait]); 7];
    replies.push(Reply::Events(vec![turns(&[])]));
    fake.answer(replies);
    assert_eq!(Tape::new().speakers(&fake.config(), &never()).await.unwrap(), []);
    let calls = fake.calls();
    assert_eq!(calls.iter().filter(|call| call.method == "Submit").count(), 8);
    assert!(calls.iter().all(|call| call.job_id == calls[0].job_id));

    let hours = job_refusal(ErrorCode::ResourceExhausted, ErrorReason::DeviceBytes, ErrorAction::Wait, 7_200_000);
    fake.answer([Reply::Events(vec![hours])]);
    let tape = Tape::new();
    let config = fake.config();
    let asked = tokio::time::timeout(Duration::from_secs(5), tape.speakers(&config, &never())).await;
    assert!(matches!(asked, Ok(Err(EngineError::Busy))), "{asked:?}");
}

#[tokio::test]
async fn the_action_decides_over_the_code_of_a_call() {
    let tape = Tape::new();
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let short = Duration::from_millis(5);
    let done = Reply::File(b"cleaned".to_vec());

    // The card's room is taken before the stream, so a full card refuses the call.
    let wait = refusal(Code::ResourceExhausted, ErrorReason::DeviceBytes, ErrorAction::Wait, short);
    let mut replies = vec![Reply::Reason(wait.clone()); 6];
    replies.extend([Reply::Interrupted(wait), done.clone()]);
    fake.answer(replies);
    assert_eq!(tape.denoise(&fake, &never()).await.unwrap(), b"cleaned");
    assert_eq!(fake.methods().len(), 8);

    // Codes that an older engine only sends for a final refusal.
    let late = refusal(Code::DeadlineExceeded, ErrorReason::DeadlineOver, ErrorAction::CountedRetry, short);
    fake.answer([Reply::Interrupted(late.clone()), Reply::Reason(late.clone()), done]);
    assert_eq!(tape.denoise(&fake, &never()).await.unwrap(), b"cleaned");
    for reply in [Reply::Reason(late.clone()), Reply::Interrupted(late)] {
        fake.answer([reply]);
        let before = fake.methods().len();
        let failed = tape.denoise(&fake, &never()).await.unwrap_err();
        assert!(failed.to_string().contains("took too long"), "{failed:?}");
        assert_eq!(fake.methods().len(), before + 5);
    }

    // A code that is otherwise waited for.
    let gone = refusal(Code::Unavailable, ErrorReason::SourceRefused, ErrorAction::Final, Duration::ZERO);
    for reply in [Reply::Reason(gone.clone()), Reply::Interrupted(gone)] {
        fake.answer([reply]);
        let before = fake.methods().len();
        assert!(tape.denoise(&fake, &never()).await.is_err());
        assert_eq!(fake.methods().len(), before + 1);
    }
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn a_job_stream_that_ends_with_the_engines_own_refusal_is_no_lost_connection() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    let fault = refusal(Code::Internal, ErrorReason::Internal, ErrorAction::Final, Duration::ZERO);
    fake.answer([Reply::Ended(Vec::new(), fault)]);
    let tape = Tape::new();
    assert!(tape.speakers(&fake.config(), &never()).await.is_err());
    assert_eq!(fake.methods(), ["Submit", "Cancel"]);
}

#[tokio::test]
async fn a_refusal_is_told_by_its_reason_and_not_by_the_engines_text() {
    let tape = Tape::new();
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    for (code, reason, said) in [
        (Code::InvalidArgument, ErrorReason::MediaUnreadable, "it could not read the sound of this file."),
        (Code::InvalidArgument, ErrorReason::MediaProtected, "the file is protected against copying."),
        (Code::InvalidArgument, ErrorReason::SourceMissing, "it did not find the file in the shared folder."),
        (Code::InvalidArgument, ErrorReason::PromptTooLong, "the description of the sound is too long."),
        (Code::Internal, ErrorReason::Internal, "it failed. Its log says why."),
    ] {
        fake.answer([Reply::Reason(refusal(code, reason, ErrorAction::Final, Duration::ZERO))]);
        let failed = tape.denoise(&fake, &never()).await.unwrap_err();
        assert_eq!(failed.to_string(), format!("The audio engine: {said}"));
    }
}

#[tokio::test]
async fn a_model_that_never_fits_the_card_is_final_and_says_so() {
    let fake = FakeEngine::start(&["media.denoise"]).unwrap();
    let never_fits = old_refusal(Code::FailedPrecondition, ErrorReason::ExceedsVramBudget, Duration::ZERO);
    fake.answer([Reply::Reason(never_fits)]);
    let refused = Tape::new().denoise(&fake, &never()).await.unwrap_err();
    assert!(matches!(&refused, EngineError::Missing(why) if why.contains("does not fit")), "{refused:?}");
    assert_eq!(fake.methods(), ["Denoise"]);
}

#[tokio::test]
async fn a_model_the_engine_could_not_load_is_not_offered_although_its_feature_is_listed() {
    let fake = FakeEngine::start(&["jobs.asr", "media.denoise", "media.loudness"]).unwrap();
    fake.script().off = vec![
        ("noise_removal".into(), "off".into(), "load_failed".into()),
        ("volume".into(), "off".into(), "reason_of_tomorrow".into()),
        // One model waits for a restart; another serves the feature now.
        ("transcription".into(), "on after restart".into(), String::new()),
    ];
    fake.script().off.push(("sound_spans".into(), "off".into(), "no_job".into()));
    fake.script().installed = vec!["dpdfnet".into(), "diar".into(), "spans".into()];
    fake.script().unserved = vec![("dpdfnet".into(), "load_failed".into()), ("spans".into(), "no_job".into())];
    let state = check(Some(&fake.config())).await;
    let clean = "This audio engine does not offer noise removal: its model could not be loaded.";
    assert_eq!(reason(&state, "clean").as_deref(), Some(clean));
    let new = "This audio engine does not offer loudness measurement: it says \"reason of tomorrow\".";
    assert_eq!(reason(&state, "loudness").as_deref(), Some(new));
    assert_eq!(reason(&state, "words"), None);
    let unused = "its model is installed, but this engine does not use it yet";
    let spans = format!("This audio engine does not offer finding a described sound: {unused}.");
    assert_eq!(reason(&state, "sound_spans"), Some(spans));
    let engine = Engine::connect(&fake.config()).await.unwrap();
    let models = ["dpdfnet (its model could not be loaded)".to_owned(), "diar".into(), format!("spans ({unused})")];
    assert_eq!(engine.installed_models().await.unwrap(), models);
}

#[tokio::test]
async fn a_cancel_reaches_the_engine_and_takes_the_sound_away() {
    let fake = FakeEngine::start(&SPEAKERS).unwrap();
    fake.answer([Reply::Silence]);
    let (tape, cancel, config) = (Tape::new(), never(), fake.config());
    let (heard, ()) = tokio::join!(tape.speakers(&config, &cancel), cancel_after(&fake, "Submit", &cancel));
    assert!(matches!(heard, Err(EngineError::Cancelled)));
    let calls = fake.calls();
    assert_eq!(fake.methods(), ["Submit", "Cancel"]);
    assert_eq!(calls[0].job_id, calls[1].job_id);
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn a_large_result_is_put_together_from_its_parts() {
    let record = |start_s, speaker: &str| DiarizeRecord { start_s, end_s: start_s + 1.0, speaker: speaker.into() };
    let diarize_records = vec![record(0.0, "SPEAKER_00"), record(1.0, "SPEAKER_01")];
    let bytes = JobResult { diarize_records, ..JobResult::default() }.encode_to_vec();
    let (first, second) = bytes.split_at(10);
    let part = |seq, last, data: &[u8]| Kind::ResultChunk(ResultChunk { seq, last, data: data.to_vec() });
    let fake = FakeEngine::start(&["jobs.diarize"]).unwrap();
    let tape = Tape::new();
    fake.answer([Reply::Events(vec![part(0, false, first), part(1, true, second)])]);
    assert_eq!(tape.speakers(&fake.config(), &never()).await.unwrap().len(), 2);
    assert_eq!(fake.methods(), ["Submit"], "an engine without jobs.collect is not asked to hold the result");

    // Without its middle part, what is left would still decode.
    fake.answer([Reply::Events(vec![part(0, false, first), part(2, true, second)])]);
    let damaged = tape.speakers(&fake.config(), &never()).await;
    assert!(matches!(damaged, Err(EngineError::Failed(_))), "{damaged:?}");
}

#[tokio::test]
async fn a_named_client_transcribes_by_job_with_the_secret_from_its_file() {
    let fake = FakeEngine::start(&["jobs.asr", "jobs.align"]).unwrap();
    fake.script().secret = Some("from-file".into());
    fake.answer([Reply::Events(vec![Kind::Result(Box::new(JobResult {
        language: "en".into(),
        ..JobResult::default()
    }))])]);
    let tape = Tape::new();
    let file = tape.path("engine-client");
    let named = EngineConfig { client: Some("opencutroom".into()), secret_file: Some(file.clone()), ..fake.config() };
    let unread = Engine::connect(&named).await;
    assert!(matches!(&unread, Err(EngineError::Missing(why)) if why.contains("cannot be read")), "{unread:?}");

    std::fs::write(file, "from-file\n").unwrap();
    let engine = Engine::connect(&named).await.unwrap();
    let wav = tape.path("tape.mov");
    let listening = Listening { wav: &wav, language: Some("en"), prompt: Some("Hi"), model: Some("whisper-1") };
    assert_eq!(engine.words(listening, silent(), &never()).await.unwrap().language, "en");
    let call = fake.calls().remove(0);
    // A priority above a client's class is refused, and clients are bulk.
    assert_eq!(call.priority, i32::from(Priority::Bulk));
    assert_eq!(call.sound.as_deref(), Some(&b"movie"[..]));
    let job = call.submit.unwrap();
    assert_eq!(job.required_features, ["jobs.asr", "jobs.align"]);
    let asr = job.asr.unwrap();
    assert_eq!((asr.model.as_str(), asr.language.as_str(), asr.initial_prompt.as_str()), ("", "en", "Hi"));
    assert!(asr.word_timestamps && asr.align_languages == ["en"]);

    let unset = EngineConfig { secret_file: None, key: None, ..named };
    assert!(matches!(Engine::connect(&unset).await, Err(EngineError::Missing(_))));
}

#[tokio::test]
async fn over_http_alone_one_call_hears_the_speakers_of_the_whole_file() {
    let server = MockServer::start().await;
    let health = ResponseTemplate::new(200).set_body_json(serde_json::json!({ "features": ["jobs.diarize"] }));
    Mock::given(method("GET")).and(path("/healthz")).respond_with(health).mount(&server).await;
    let busy = ResponseTemplate::new(429).insert_header("retry-after", "1");
    let asked =
        || Mock::given(method("POST")).and(path("/v1/audio/transcriptions")).and(header("authorization", "Bearer s"));
    asked().respond_with(busy).up_to_n_times(1).expect(1).mount(&server).await;
    let segments = serde_json::json!({ "segments": [
        { "start": 0.0, "end": 2.0, "text": "a", "speaker": "SPEAKER_01" },
        { "start": 2.0, "end": 2.5, "text": "b" },
        { "start": 3.0, "end": 4.0, "text": "c", "speaker": "SPEAKER_00" },
    ]});
    asked()
        .and(body_string_contains("diarize"))
        .and(body_string_contains("speech"))
        .respond_with(ResponseTemplate::new(200).set_body_json(segments))
        .expect(1)
        .mount(&server)
        .await;
    let fake = FakeEngine::start(&[]).unwrap();
    let config = EngineConfig {
        http_url: server.uri(),
        grpc_url: Some("http://127.0.0.1:1".into()),
        share: None,
        ..fake.config()
    };
    let tape = Tape::new();
    let start = Instant::now();
    let heard = tape.speakers(&config, &never()).await.unwrap();
    assert!(start.elapsed() >= Duration::from_secs(1));
    assert_eq!(heard.iter().map(|turn| turn.speaker).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(std::fs::read_dir(tape.path("work")).unwrap().count(), 0, "the sound is removed");
}

#[tokio::test]
async fn loudness_is_measured_only_when_offered() {
    let fake = FakeEngine::start(&["media.loudness"]).unwrap();
    let tape = Tape::new();
    let engine = Engine::connect(&fake.config()).await.unwrap();
    let loudness = engine.loudness(&tape.path("tape.mov"), &never()).await.unwrap();
    assert_eq!(loudness, Loudness { integrated_lufs: Some(-23.0), true_peak_dbtp: None });
    assert_eq!(fake.shared_files().unwrap(), 0);

    let without = EngineConfig { share: None, ..fake.config() };
    let state = check(Some(&without)).await;
    assert_eq!(reason(&state, "loudness").as_deref(), Some("No folder is shared with the audio engine."));
    let refused = Engine::connect(&without).await.unwrap().loudness(&tape.path("tape.mov"), &never()).await;
    assert!(matches!(&refused, Err(EngineError::Missing(why)) if why.contains("No folder")), "{refused:?}");
    assert_eq!(fake.methods(), ["Loudness"]);
}
