//! The `/v1/sound` calls, with answers in the shapes of `OpenSoundRoom`'s contract as the gateway passes them on.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use super::*;
use crate::{
    provider::Polled,
    sound::{SoundKind, SoundLicence, SoundRequest},
    testing::{Folder, Seen, serve},
};

const JOB: &str = "11111111-1111-7111-8111-111111111111";
const OUT: &str = "22222222-2222-4222-8222-222222222222";

fn job(status: &str, licence_url: &str) -> Value {
    json!({ "job_id": JOB, "operation": "music", "status": status, "progress": 0.4,
        "summary": "Waiting: no card is free\nnow", "error": "the card\nran out of memory.",
        "outputs": [{ "id": OUT, "url": format!("/v1/sound/outputs/{OUT}"), "media_type": "audio/flac", "bytes": 4,
            "origin": { "type": "generated", "model": "ace", "revision": "d4a0b288b8", "prompt": "x", "seed": 7,
                "licence": { "id": "MIT", "url": licence_url, "home_use_only": false }, "asked": { "seconds": 30 } },
            "measured": { "seconds": 30.02, "sample_rate": 48000, "channels": 2, "loudness_lufs": -14.1,
                "peak_dbtp": -1.0 } }] })
}

async fn provider(
    answer: impl Fn(&Seen) -> Response + Clone + Send + Sync + 'static,
) -> (HearthProvider, crate::testing::Log) {
    let (url, log) = serve(answer).await;
    (HearthProvider::new(HearthConfig::new(url, "secret-key")).unwrap(), log)
}

fn request(sound: SoundKind) -> SoundRequest {
    SoundRequest {
        sound,
        model: "ace".into(),
        prompt: "a calm piano".into(),
        seconds: 30.0,
        bpm: None,
        key: None,
        lyrics: None,
        seed: None,
        count: 1,
    }
}

#[tokio::test]
async fn a_request_holds_only_what_was_asked_for() {
    let accepted = json!({ "job_id": JOB, "status": "queued", "poll": format!("/v1/sound/jobs/{JOB}") }).to_string();
    let (hearth, log) = provider(move |_| (StatusCode::ACCEPTED, accepted.clone()).into_response()).await;
    let song = SoundRequest { bpm: Some(120), lyrics: Some("la la".into()), ..request(SoundKind::Music) };
    assert_eq!(hearth.start_sound(&song).await.unwrap(), JOB);
    hearth.start_sound(&request(SoundKind::Music)).await.unwrap();
    hearth.start_sound(&request(SoundKind::SoundEffect)).await.unwrap();
    let log = log.lock().unwrap();
    assert_eq!((log[0].method.as_str(), log[0].path.as_str()), ("POST", "/v1/sound/jobs"));
    assert_eq!(log[0].authorization.as_deref(), Some("Bearer secret-key"));
    let bodies: Vec<Value> = log.iter().map(|seen| serde_json::from_str(&seen.body).unwrap()).collect();
    let base = json!({ "prompt": "a calm piano", "model": "ace", "seconds": 30.0, "count": 1, "format": "flac" });
    let with = |more: Value| {
        let mut params = base.clone();
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    let with_words = with(json!({ "bpm": 120, "instrumental": false, "lyrics": "la la" }));
    assert_eq!(bodies[0], json!({ "operation": "music", "params": with_words }));
    assert_eq!(bodies[1], json!({ "operation": "music", "params": with(json!({ "instrumental": true })) }));
    assert_eq!(bodies[2], json!({ "operation": "sound_effect", "params": base }));
}

#[tokio::test]
async fn a_job_is_read_with_what_it_waits_for_and_what_it_made() {
    for status in ["queued", "running", "succeeded", "failed", "cancelled"] {
        let answer = job(status, "https://example.org/mit").to_string();
        let (hearth, _) = provider(move |_| answer.clone().into_response()).await;
        let state = hearth.sound_state(JOB).await.unwrap();
        let right = match (status, &state) {
            ("queued" | "running", Polled::Waiting(at)) => {
                assert_eq!((at.fraction, at.message.as_str()), (0.4, "Waiting: no card is free now"));
                true
            }
            ("succeeded", Polled::Done(made)) => {
                assert_eq!((made[0].id.as_str(), made[0].extension, made[0].seconds), (OUT, "flac", 30.02));
                assert_eq!((made[0].revision.as_str(), made[0].seed), ("d4a0b288b8", Some(7)));
                assert_eq!(made[0].licence.url.as_deref(), Some("https://example.org/mit"));
                true
            }
            ("failed", Polled::Failed(why)) => {
                assert_eq!(why, "Hearth could not make the sound: the card ran out of memory.");
                true
            }
            ("cancelled", Polled::Failed(_)) => true,
            _ => false,
        };
        assert!(right, "{status}: {state:?}");
    }
}

#[tokio::test]
async fn a_sound_without_a_licence_is_refused_and_a_link_is_a_web_address() {
    let (hearth, _) = provider(|_| job("succeeded", "javascript:alert(1)").to_string().into_response()).await;
    let state = hearth.sound_state(JOB).await.unwrap();
    let plain = SoundLicence { id: "MIT".into(), url: None, home_use_only: false };
    assert!(matches!(&state, Polled::Done(made) if made[0].licence == plain), "{state:?}");
    let mut bare = job("succeeded", "");
    bare["outputs"][0]["origin"].as_object_mut().unwrap().remove("licence");
    let (hearth, _) = provider(move |_| bare.to_string().into_response()).await;
    assert_eq!(hearth.sound_state(JOB).await.unwrap_err().code(), "generation_failed");
}

#[tokio::test]
async fn cancelling_and_saving_use_the_jobs_and_outputs_paths() {
    let (hearth, log) = provider(|seen| {
        if seen.path.ends_with("/cancel") {
            job("cancelled", "").to_string().into_response()
        } else {
            b"fLaC".as_slice().into_response()
        }
    })
    .await;
    hearth.cancel_sound(JOB).await.unwrap();
    let folder = Folder::new();
    let file = folder.path().join("a.flac");
    hearth.save_sound(OUT, &file).await.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"fLaC");
    assert_eq!(hearth.cancel_sound("../videos").await.unwrap_err().code(), "generation_failed");
    let seen: Vec<String> = log.lock().unwrap().iter().map(|s| format!("{} {}", s.method, s.path)).collect();
    assert_eq!(seen, [format!("POST /v1/sound/jobs/{JOB}/cancel"), format!("GET /v1/sound/outputs/{OUT}")]);
}

#[tokio::test]
async fn the_services_own_words_come_with_a_refusal() {
    let refusal = r#"{"code":"bad_params","message":"Ace takes no key.","field":"params.key"}"#;
    let (hearth, _) = provider(move |_| (StatusCode::UNPROCESSABLE_ENTITY, refusal).into_response()).await;
    let error = hearth.start_sound(&request(SoundKind::Music)).await.unwrap_err();
    assert_eq!((error.code(), error.to_string().as_str()), ("invalid_request", "Hearth said: Ace takes no key."));
    let off = r#"{"code":"source_unavailable","message":"the music and sound service is not answering"}"#;
    let (hearth, _) = provider(move |_| (StatusCode::BAD_GATEWAY, off).into_response()).await;
    let error = hearth.start_sound(&request(SoundKind::Music)).await.unwrap_err();
    assert_eq!(error.to_string(), "Hearth said: the music and sound service is not answering.");
}
