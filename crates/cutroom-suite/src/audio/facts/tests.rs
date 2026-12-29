//! The analysis against the fake engine, with recorded answers, and the route with a fake server state.

use std::future::{Future, ready};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cutroom_core::Store;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::routes::{Listener, SoundFile, SoundState, Started, router};
use super::*;
use crate::SuiteError;
use crate::audio::Recording;
use crate::audio::fixtures::{FakeEngine, Reply};
use crate::audio::proto::{
    AnalysisSlotReport, Delivery, DiarizeRecord, LabelScore, NoiseReport, TurnVoice, job_event::Kind as Event,
};
use crate::voice::extract::Heard;

const ALL: [&str; 7] = [
    "jobs.diarize",
    "jobs.collect",
    "jobs.analysis.events",
    "jobs.analysis.noise",
    "jobs.analysis.delivery",
    "jobs.analysis.affect",
    "media.loudness",
];

struct Tape {
    dir: tempfile::TempDir,
    ffmpeg: PathBuf,
}

impl Tape {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ffmpeg = dir.path().join("ffmpeg");
        cutroom_core::fixtures::write_program(&ffmpeg, "#!/bin/sh\nfor last; do :; done\nprintf sound > \"$last\"\n")
            .unwrap();
        std::fs::write(dir.path().join("tape.mov"), "movie").unwrap();
        Self { dir, ffmpeg }
    }

    async fn listen(&self, fake: &FakeEngine, ask: Ask<'_>) -> Listened {
        let (file, work_dir) = (self.dir.path().join("tape.mov"), self.dir.path().join("work"));
        let recording = Recording { ffmpeg: &self.ffmpeg, file: &file, heard: Heard::One(0), work_dir: &work_dir };
        let engine = Engine::connect(&fake.config()).await.unwrap();
        engine.listen(recording, Some(ask), &|_, _| {}, &CancellationToken::new()).await.unwrap()
    }

    async fn find(&self, fake: &FakeEngine, phrases: &[String]) -> Result<Vec<SoundMoment>, EngineError> {
        let (file, work_dir) = (self.dir.path().join("tape.mov"), self.dir.path().join("work"));
        let recording = Recording { ffmpeg: &self.ffmpeg, file: &file, heard: Heard::One(0), work_dir: &work_dir };
        let engine = Engine::connect(&fake.config()).await.unwrap();
        engine.find_sounds(recording, phrases, &|_, _| {}, &CancellationToken::new()).await
    }
}

fn word(start: f64, end: f64) -> SpokenWord {
    SpokenWord { text: "hello".into(), start, end }
}

/// Four seconds of silence between the second word and the third.
fn spoken() -> Vec<Spoken> {
    vec![Spoken { start: 0.0, end: 9.0, words: vec![word(0.0, 1.0), word(1.2, 2.0), word(6.0, 9.0)] }]
}

fn turn(start: f64, wpm: f64, louder: f64, emotion: &str) -> TurnVoice {
    TurnVoice {
        start_s: start,
        end_s: start + 4.0,
        speaker: "SPEAKER_00".into(),
        affect: vec![LabelScore { label: emotion.into(), score: 0.9 }],
        delivery: Some(Delivery {
            words_per_minute: Some(wpm),
            loudness_delta_db: Some(louder),
            ..Delivery::default()
        }),
        ..TurnVoice::default()
    }
}

fn report(slot: &str, state: AnalysisSlotState, reason: &str) -> AnalysisSlotReport {
    AnalysisSlotReport { slot: slot.into(), state: state.into(), reason: reason.into(), ..Default::default() }
}

/// An engine's recorded answer: the events slot had no room, the rest ran.
fn answer() -> Event {
    let records = [(0.0, 5.0, "SPEAKER_00"), (5.0, 8.0, "SPEAKER_01")];
    let analysis = Analysis {
        slots: vec![
            report("events", AnalysisSlotState::Skipped, "no_room"),
            report("noise", AnalysisSlotState::Done, ""),
            report("delivery", AnalysisSlotState::Done, ""),
        ],
        noise: Some(NoiseReport { background_db: Some(-52.0), speech_over_noise_db: Some(24.0), ..Default::default() }),
        loud_sounds: vec![SoundEvent {
            label: "loud_sound".into(),
            start_s: 12.0,
            end_s: 13.0,
            over_background_db: Some(27.0),
            ..Default::default()
        }],
        turns: vec![turn(20.0, 120.0, 0.0, "neutral"), turn(30.0, 130.0, 6.0, "happy"), turn(40.0, 200.0, 1.0, "sad")],
        ..Analysis::default()
    };
    let record =
        |(start_s, end_s, speaker): (f64, f64, &str)| DiarizeRecord { start_s, end_s, speaker: speaker.into() };
    Event::Result(Box::new(JobResult {
        diarize_records: records.into_iter().map(record).collect(),
        analysis: Some(analysis),
        ..JobResult::default()
    }))
}

fn fake(features: &[&str]) -> FakeEngine {
    let fake = FakeEngine::start(features).unwrap();
    fake.answer([Reply::Events(vec![answer()])]);
    fake
}

fn kinds(analysed: &Analysed) -> Vec<&str> {
    let mut kinds: Vec<&str> = analysed.moments.iter().map(|m| m.kind.as_str()).collect();
    kinds.sort_unstable();
    kinds
}

#[tokio::test]
async fn one_job_hears_the_speakers_and_the_sound_and_a_skipped_part_keeps_its_reason() {
    let (tape, fake) = (Tape::new(), fake(&ALL));
    let words = spoken();
    let listened = tape.listen(&fake, Ask { words: &words, emotion: false }).await;
    assert_eq!(listened.turns.unwrap().len(), 2);
    let analysed = listened.analysed.unwrap();
    assert_eq!(kinds(&analysed), ["faster", "loud", "louder", "pause"]);
    let facts = &analysed.facts;
    assert_eq!((facts.loudness_lufs, facts.background_db), (Some(-23.0), Some(-52.0)));
    assert_eq!(facts.talk, [(1, 5.0), (2, 3.0)]);
    assert_eq!(
        facts.skipped,
        [Skipped { part: "events".into(), reason: "there is no free memory for its model now".into() }]
    );
    let pause = analysed.moments.iter().find(|m| m.kind == "pause").unwrap();
    assert_eq!((pause.start_s, pause.end_s), (2.0, 6.0));

    let calls = fake.calls();
    assert_eq!(fake.methods().iter().filter(|m| **m == "Submit").count(), 1, "{:?}", fake.methods());
    let request = calls.iter().find_map(|call| call.submit.clone()).unwrap();
    let asked = request.analysis.clone().unwrap();
    assert_eq!((asked.events.as_str(), asked.affect.as_str(), asked.noise, asked.delivery), ("auto", "", true, true));
    let features = ["jobs.diarize", "jobs.analysis.events", "jobs.analysis.noise", "jobs.analysis.delivery"];
    assert!(features.iter().all(|f| request.required_features.iter().any(|r| r == f)), "{request:?}");
    assert!(request.diarization.unwrap().enabled);
    assert_eq!(request.source.unwrap().reduced_to_hz, 0, "the analysis hears the whole band");
    assert_eq!(fake.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn the_pace_is_read_from_our_words_when_the_engine_names_none() {
    let (tape, fake) = (Tape::new(), fake(&ALL));
    // Four turns of four seconds by one speaker, whose delivery comes without a pace; the last is spoken twice as fast.
    let turns = [0.0, 10.0, 20.0, 30.0].map(|start| {
        let mut turn = turn(start, 0.0, 0.0, "neutral");
        turn.delivery.as_mut().unwrap().words_per_minute = None;
        turn
    });
    let result =
        JobResult { analysis: Some(Analysis { turns: turns.to_vec(), ..Analysis::default() }), ..JobResult::default() };
    fake.answer([Reply::Events(vec![Event::Result(Box::new(result))])]);
    let said = |start: f64, step: f64, count: u32| {
        let words = (0..count).map(|n| word(f64::from(n).mul_add(step, start), f64::from(n + 1).mul_add(step, start)));
        Spoken { start, end: start + 4.0, words: words.collect() }
    };
    let words = [said(0.0, 0.5, 8), said(10.0, 0.5, 8), said(20.0, 0.5, 8), said(30.0, 0.25, 16)];
    let analysed = tape.listen(&fake, Ask { words: &words, emotion: false }).await.analysed.unwrap();
    let fast: Vec<f64> = analysed.moments.iter().filter(|m| m.kind == "faster").map(|m| m.start_s).collect();
    assert_eq!(fast, [30.0]);
    assert!(analysed.facts.words && analysed.facts.skipped.is_empty(), "{:?}", analysed.facts);
}

#[tokio::test]
async fn how_a_slot_ended_is_told_in_words_also_for_a_code_or_state_of_a_newer_engine() {
    let (tape, fake) = (Tape::new(), fake(&ALL));
    let slots = vec![
        report("events", AnalysisSlotState::Skipped, "does_not_fit"),
        report("noise", AnalysisSlotState::Failed, "load_failed"),
        report("delivery", AnalysisSlotState::Partial, "code_of_tomorrow"),
        report("sound_spans", AnalysisSlotState::Skipped, "no_job"),
        AnalysisSlotReport { slot: "affect".into(), state: 4242, ..Default::default() },
    ];
    let result = JobResult { analysis: Some(Analysis { slots, ..Analysis::default() }), ..JobResult::default() };
    fake.answer([Reply::Events(vec![Event::Result(Box::new(result))])]);
    let facts = tape.listen(&fake, Ask { words: &spoken(), emotion: false }).await.analysed.unwrap().facts;
    let told: Vec<_> = facts.skipped.iter().map(|s| (s.part.as_str(), s.reason.as_str())).collect();
    assert_eq!(
        told,
        [
            ("events", "its model does not fit on the graphics card"),
            ("noise", "its model could not be loaded"),
            ("delivery", "only in part: code of tomorrow"),
            ("sound_spans", "its model is installed, but this engine does not use it yet"),
            ("affect", "the engine gave no reason"),
        ]
    );
}

#[tokio::test]
async fn only_what_the_engine_lists_is_asked_for() {
    let (tape, fake) = (Tape::new(), fake(&["jobs.diarize", "jobs.analysis.noise"]));
    let analysed = tape.listen(&fake, Ask { words: &[], emotion: true }).await.analysed.unwrap();
    let request = fake.calls().iter().find_map(|call| call.submit.clone()).unwrap();
    let asked = request.analysis.unwrap();
    assert_eq!((asked.events.as_str(), asked.affect.as_str(), asked.noise, asked.delivery), ("", "", true, false));
    assert!(!fake.methods().contains(&"Loudness"));
    let parts: Vec<&str> = analysed.facts.skipped.iter().map(|s| s.part.as_str()).collect();
    for part in ["events", "delivery", "loudness", "emotion", "pauses"] {
        assert!(parts.contains(&part), "{part}: {parts:?}");
    }
    assert!(analysed.facts.skipped.iter().all(|s| !s.reason.is_empty()));
}

#[tokio::test]
async fn emotion_is_absent_unless_allowed() {
    let tape = Tape::new();
    let off = tape.listen(&fake(&ALL), Ask::default()).await.analysed.unwrap();
    assert!(!kinds(&off).contains(&"emotion"));
    assert!(!off.facts.emotion_asked);
    let allowed = fake(&ALL);
    let on = tape.listen(&allowed, Ask { words: &[], emotion: true }).await.analysed.unwrap();
    let request = allowed.calls().iter().find_map(|call| call.submit.clone()).unwrap();
    assert_eq!(request.analysis.unwrap().affect, "auto");
    let guessed: Vec<&str> = on.moments.iter().filter(|m| m.kind == "emotion").map(|m| m.label.as_str()).collect();
    assert_eq!((guessed.len(), on.facts.emotion_asked), (2, true), "neutral says nothing: {guessed:?}");
}

#[tokio::test]
async fn a_scale_beside_the_emotions_is_no_emotion() {
    // As the engine of contract 1.25 answers: three emotions from 0 to 1, and two scales from 0 to 6.
    let scored = |angry: f64, happy: f64| {
        let scores = [("angry", angry), ("happy", happy), ("sad", 0.05), ("arousal", 3.2), ("valence", 4.1)];
        let affect = scores.map(|(label, score)| LabelScore { label: label.into(), score }).to_vec();
        TurnVoice { affect, ..turn(0.0, 120.0, 0.0, "neutral") }
    };
    let turns = vec![scored(0.1, 0.7), scored(0.1, 0.2)];
    let result = JobResult { analysis: Some(Analysis { turns, ..Analysis::default() }), ..JobResult::default() };
    let (tape, fake) = (Tape::new(), fake(&ALL));
    fake.answer([Reply::Events(vec![Event::Result(Box::new(result))])]);
    let analysed = tape.listen(&fake, Ask { words: &[], emotion: true }).await.analysed.unwrap();
    let moments = analysed.moments.iter().filter(|m| m.kind == "emotion");
    let guessed: Vec<(&str, f64)> = moments.map(|m| (m.label.as_str(), m.score)).collect();
    assert_eq!(guessed, [("happy", 0.7)]);
}

#[test]
fn a_voice_under_its_noise_is_told_with_one_sign() {
    let facts = |over| Facts { speech_over_noise_db: Some(over), ..Facts::default() };
    assert_eq!(summary("m", &facts(-10.0)), "m: voice -10 dB");
    assert_eq!(summary("m", &facts(24.0)), "m: voice +24 dB");
}

#[tokio::test]
async fn a_sound_described_in_words_is_looked_for_only_with_its_model() {
    let tape = Tape::new();
    let without = fake(&ALL);
    let phrases = vec!["applause".to_owned(), "a dog barking".to_owned()];
    assert!(matches!(tape.find(&without, &phrases).await, Err(EngineError::Missing(_))));
    assert!(!without.methods().contains(&"Submit"));

    let with = FakeEngine::start(&["jobs.analysis.sound_spans"]).unwrap();
    let span = SoundEvent { label: "applause".into(), start_s: 3.0, end_s: 4.0, score: 0.7, ..Default::default() };
    let analysis = Analysis { sound_spans: vec![span], ..Analysis::default() };
    let result = JobResult { analysis: Some(analysis), ..JobResult::default() };
    with.answer([Reply::Events(vec![Event::Result(Box::new(result))])]);
    let found = tape.find(&with, &phrases).await.unwrap();
    assert_eq!((found[0].kind.as_str(), found[0].label.as_str(), found[0].start_s), ("sound", "applause", 3.0));
    let request = with.calls().iter().find_map(|call| call.submit.clone()).unwrap();
    let asked = request.analysis.unwrap();
    assert_eq!((asked.sound_spans.as_str(), asked.sound_prompts), ("auto", phrases));
    assert!(request.diarization.is_none());
}

#[test]
fn the_summary_of_forty_files_stays_under_four_thousand_characters() {
    let facts = Facts {
        loudness_lufs: Some(-18.4),
        background_db: Some(-52.0),
        speech_over_noise_db: Some(24.0),
        talk: (1..=6).map(|speaker| (speaker, 3725.0)).collect(),
        ..Facts::default()
    };
    let lines: Vec<String> = (0..40).map(|_| summary(&uuid::Uuid::new_v4().to_string(), &facts)).collect();
    assert!(lines[0].contains("-18 LUFS") && lines[0].contains("S1 62:05"), "{}", lines[0]);
    let size = serde_json::to_string(&lines).unwrap().len();
    assert!(size < 4_000, "{size}");
    assert!(summary("m", &Facts::default()).contains("nothing measured"));
}

/// The media and sounds of each job asked for.
type Asks = Vec<(Vec<String>, Vec<String>)>;

/// The server, as the route sees it.
#[derive(Clone)]
struct Server {
    store: Store,
    files: Arc<Mutex<Vec<SoundFile>>>,
    listener: Arc<Mutex<Result<Listener, String>>>,
    emotion: bool,
    jobs: Arc<Mutex<Asks>>,
    /// A job already waiting or running.
    running: Arc<Mutex<Option<Value>>>,
}

impl SoundState for Server {
    fn store(&self) -> &Store {
        &self.store
    }

    fn emotion_wanted(&self) -> bool {
        self.emotion
    }

    fn recordings(&self, _: &str) -> impl Future<Output = Result<Vec<SoundFile>, SuiteError>> + Send {
        ready(Ok(self.files.lock().unwrap().clone()))
    }

    fn listener(&self) -> impl Future<Output = Result<Listener, String>> + Send {
        ready(self.listener.lock().unwrap().clone())
    }

    fn listening(&self, _: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send {
        ready(Ok(self.running.lock().unwrap().clone()))
    }

    fn start_sound_facts(
        &self,
        _: &str,
        media: Vec<String>,
        phrases: Vec<String>,
    ) -> impl Future<Output = Result<Started, SuiteError>> + Send {
        self.jobs.lock().unwrap().push((media, phrases));
        ready(Ok(Started::Job(json!({ "id": "j", "state": "queued" }))))
    }
}

struct Room {
    server: Server,
    base: String,
    _dir: tempfile::TempDir,
}

impl Room {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let file = |id: &str| SoundFile { media_id: id.into(), file_key: format!("key-{id}") };
        let server = Server {
            store,
            files: Arc::new(Mutex::new(vec![file("a"), file("b")])),
            listener: Arc::new(Mutex::new(Ok(Listener { key: "e1".into(), ..Listener::default() }))),
            emotion: false,
            jobs: Arc::default(),
            running: Arc::default(),
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = router::<Server>().split_for_parts().0.with_state(server.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { server, base, _dir: dir }
    }

    /// Keeps an analysis of `media` with a laugh and a guess at an emotion.
    async fn heard(&self, media: &str) {
        let moment =
            |kind: &str, score| SoundMoment { kind: kind.into(), label: kind.into(), start_s: 1.0, end_s: 2.0, score };
        let skipped = vec![Skipped { part: "events".into(), reason: "no room".into() }];
        let facts = Facts { loudness_lufs: Some(-20.0), skipped, ..Facts::default() };
        let analysed = Analysed { facts, moments: vec![moment("laughter", 0.8), moment("emotion", 0.9)] };
        let (analysis, moments) = analysed.kept("p", media, &format!("key-{media}"), "e1");
        self.server.store.save_sound(analysis, moments).await.unwrap();
    }

    async fn get(&self, query: &str) -> (StatusCode, Value) {
        let url = format!("{}/api/projects/p/sound-facts{query}", self.base);
        let answer = reqwest::Client::new().get(url).send().await.unwrap();
        (answer.status(), answer.json().await.unwrap_or_default())
    }

    fn jobs(&self) -> Asks {
        std::mem::take(&mut self.server.jobs.lock().unwrap())
    }
}

#[tokio::test]
async fn a_job_already_listening_is_shown_and_no_other_is_started() {
    let room = Room::new().await;
    *room.server.running.lock().unwrap() = Some(json!({ "id": "busy" }));
    let (_, body) = room.get("").await;
    assert_eq!((&body["job"]["id"], room.jobs()), (&json!("busy"), vec![]), "{body}");
    // Nothing to hear: the job is about other recordings, so there is nothing to wait for.
    room.heard("a").await;
    room.heard("b").await;
    let (_, body) = room.get("").await;
    assert_eq!((body["job"].clone(), room.jobs()), (Value::Null, vec![]), "{body}");
}

#[tokio::test]
async fn only_what_is_unheard_starts_a_job_and_a_second_request_sends_none() {
    let room = Room::new().await;
    room.heard("a").await;
    let (status, body) = room.get("").await;
    assert_eq!((status, &body["job"]["id"]), (StatusCode::OK, &json!("j")), "{body}");
    assert_eq!(room.jobs(), [(vec!["b".to_owned()], vec![])]);
    room.heard("b").await;
    let (_, body) = room.get("").await;
    assert_eq!((body["job"].clone(), room.jobs()), (Value::Null, vec![]));
    assert_eq!(body["files"].as_array().unwrap().len(), 2);
    assert_eq!(body["skipped"], json!(["events: no room (2 files)"]));

    // Another file under the same id, and another engine, are heard again.
    room.server.files.lock().unwrap()[0].file_key = "changed".into();
    room.get("").await;
    assert_eq!(room.jobs(), [(vec!["a".to_owned()], vec![])]);
    *room.server.listener.lock().unwrap() = Ok(Listener { key: "e2".into(), ..Listener::default() });
    room.get("?media=b").await;
    assert_eq!(room.jobs(), [(vec!["b".to_owned()], vec![])]);
}

#[tokio::test]
async fn moments_are_paged_and_emotion_is_left_out_unless_allowed() {
    let room = Room::new().await;
    room.heard("a").await;
    room.heard("b").await;
    let (_, first) = room.get("?limit=1").await;
    assert_eq!(first["items"][0]["kind"], "laughter", "{first}");
    assert_eq!(first["caveats"].as_array().unwrap().len(), 1);
    let cursor = first["next_cursor"].as_str().unwrap();
    let (_, second) = room.get(&format!("?limit=1&cursor={cursor}")).await;
    assert_eq!((second["items"].as_array().unwrap().len(), &second["next_cursor"]), (1, &Value::Null));
    assert_eq!(second["files"], json!([]), "the lines of the files are on the first page");
    let (_, emotion) = room.get("?kind=emotion").await;
    assert_eq!(emotion["items"], json!([]));
}

#[tokio::test]
async fn a_wrong_query_is_refused_and_an_absent_engine_is_said() {
    let room = Room::new().await;
    let (status, body) = room.get("?kind=shouting").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(room.get("?sounds=applause").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(room.get("?media=zzz").await.0, StatusCode::NOT_FOUND);
    assert_eq!(room.get("?cursor=nothing").await.0, StatusCode::BAD_REQUEST);
    room.jobs();

    *room.server.listener.lock().unwrap() = Err("The audio engine is not set up.".into());
    room.heard("a").await;
    let (status, body) = room.get("").await;
    assert_eq!((status, &body["note"]), (StatusCode::OK, &json!("The audio engine is not set up.")));
    assert_eq!((body["items"].as_array().unwrap().len(), room.jobs()), (1, vec![]));

    let no_sounds = Some("No model for that.".to_owned());
    *room.server.listener.lock().unwrap() = Ok(Listener { key: "e1".into(), emotion: false, no_sounds });
    let (_, body) = room.get("?media=a&sounds=applause").await;
    assert_eq!((&body["note"], room.jobs()), (&json!("No model for that."), vec![]));
    *room.server.listener.lock().unwrap() = Ok(Listener { key: "e1".into(), ..Listener::default() });
    room.get("?media=a&sounds=applause,a%20dog").await;
    assert_eq!(room.jobs(), [(vec!["a".to_owned()], vec!["applause".to_owned(), "a dog".to_owned()])]);
}
