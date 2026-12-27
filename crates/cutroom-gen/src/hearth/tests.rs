use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use base64::engine::general_purpose::STANDARD;

use super::*;
use crate::testing::{Folder, Seen, serve};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

fn record(status: &str) -> String {
    format!(
        r#"{{"id":"video-0123456789abcdef","object":"video","model":"m","status":"{status}","progress":0,
        "created_at":1,"seconds":"5","size":"960x544"}}"#
    )
}

fn hearth(seen: &Seen) -> Response {
    match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/hearth/status") => {
            r#"{"models":[{"id":"ltx","kind":"video","available":true,"capabilities":["image-to-video"]}]}"#
                .into_response()
        }
        ("POST", "/v1/images/generations") => {
            format!(r#"{{"data":[{{"b64_json":"{}"}}]}}"#, STANDARD.encode(PNG)).into_response()
        }
        ("POST", "/v1/videos") => record("queued").into_response(),
        ("GET", "/v1/videos/video-0123456789abcdef") => record("completed").into_response(),
        ("GET", "/v1/videos/video-0123456789abcdef/content") => b"MP4DATA".as_slice().into_response(),
        ("POST", "/v1/chat/completions") => {
            r#"{"choices":[{"message":{"content":"  a better prompt ","reasoning":"x"}}]}"#.into_response()
        }
        _ => (StatusCode::NOT_FOUND, r#"{"detail":"no such video"}"#).into_response(),
    }
}

async fn provider(answer: fn(&Seen) -> Response) -> (HearthProvider, crate::testing::Log) {
    let (url, log) = serve(answer).await;
    let mut config = HearthConfig::new(url.clone(), "secret-key");
    config.swap_url = Some(format!("{url}/v1"));
    config.chat_url = Some(format!("{url}/v1/"));
    (HearthProvider::new(config).unwrap(), log)
}

#[tokio::test]
async fn reads_models_from_the_status_with_the_key() {
    let (hearth, log) = provider(hearth).await;
    let catalog = hearth.catalog().await.unwrap();
    assert_eq!(catalog.models[0].id, "ltx");
    assert_eq!(log.lock().unwrap()[0].authorization.as_deref(), Some("Bearer secret-key"));
}

#[tokio::test]
async fn video_request_is_multipart_with_the_first_frame() {
    let (hearth, log) = provider(hearth).await;
    let request = VideoRequest {
        model: "ltx".into(),
        prompt: "a dog runs".into(),
        seconds: 4.5,
        size: "544x960".into(),
        first_frame: Some(Picture { bytes: PNG.to_vec(), content_type: "image/png".into() }),
        last_frame: None,
    };
    assert_eq!(hearth.start_video(&request).await.unwrap(), "video-0123456789abcdef");
    let seen = log.lock().unwrap()[0].clone();
    for expected in [
        "name=\"model\"\r\n\r\nltx",
        "name=\"prompt\"\r\n\r\na dog runs",
        "name=\"seconds\"\r\n\r\n4.5",
        "name=\"size\"\r\n\r\n544x960",
        "name=\"input_reference\"; filename=\"frame.png\"",
        "Content-Type: image/png",
    ] {
        assert!(seen.body.contains(expected), "missing {expected:?} in {}", seen.body);
    }
}

#[tokio::test]
async fn picture_request_asks_for_base64_and_decodes_it() {
    let (hearth, log) = provider(hearth).await;
    let request = ImageRequest { model: "flux".into(), prompt: "a house".into(), size: "1024x1024".into() };
    let picture = hearth.image(&request).await.unwrap();
    assert_eq!((picture.bytes.as_slice(), picture.content_type.as_str()), (PNG, "image/png"));
    let body: serde_json::Value = serde_json::from_str(&log.lock().unwrap()[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({ "model": "flux", "prompt": "a house", "n": 1, "size": "1024x1024",
            "response_format": "b64_json" })
    );
}

#[tokio::test]
async fn completed_video_is_saved_whole() {
    let (hearth, _) = provider(hearth).await;
    let folder = Folder::new();
    let target = folder.path().join("clip.mp4");
    assert_eq!(hearth.video_state("video-0123456789abcdef").await.unwrap(), VideoState::Completed);
    hearth.save_video("video-0123456789abcdef", &target).await.unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"MP4DATA");
    assert!(!folder.path().join("clip.part").exists());
}

#[tokio::test]
async fn a_video_that_is_gone_leaves_no_file() {
    let (hearth, _) = provider(hearth).await;
    let folder = Folder::new();
    let target = folder.path().join("clip.mp4");
    let error = hearth.save_video("video-gone", &target).await.unwrap_err();
    assert_eq!(error.to_string(), "Hearth said: no such video.");
    assert!(!target.exists() && !folder.path().join("clip.part").exists());
    assert_eq!(hearth.video_state("../escape").await.unwrap_err().code(), "generation_failed");
}

#[tokio::test]
async fn an_over_long_video_id_never_reaches_the_url() {
    let (hearth, log) = provider(hearth).await;
    let error = hearth.video_state(&"v".repeat(129)).await.unwrap_err();
    assert_eq!(error.to_string(), "Hearth sent an unusable video id.");
    assert!(log.lock().unwrap().is_empty());
    let longest = hearth.video_state(&"v".repeat(128)).await.unwrap_err();
    assert_eq!(longest.to_string(), "Hearth said: no such video.");
}

#[tokio::test]
async fn rewrite_sends_no_key_to_the_chat_server() {
    let (hearth, log) = provider(hearth).await;
    assert_eq!(hearth.rewrite("glimmer", "system", "user", &[]).await.unwrap(), "a better prompt");
    let seen = log.lock().unwrap()[0].clone();
    assert_eq!((seen.path.as_str(), seen.authorization), ("/v1/chat/completions", None));
}

#[tokio::test]
async fn refusals_become_typed_errors_without_the_key() {
    let (unauthorized, _) = provider(|_| (StatusCode::UNAUTHORIZED, r#"{"detail":"no"}"#).into_response()).await;
    assert_eq!(unauthorized.catalog().await.unwrap_err().code(), "generation_unauthorized");
    let (full, _) = provider(|_| {
        (StatusCode::TOO_MANY_REQUESTS, [("Retry-After", "60")], r#"{"detail":"too many videos waiting"}"#)
            .into_response()
    })
    .await;
    let request = VideoRequest {
        model: "m".into(),
        prompt: "p".into(),
        seconds: 5.0,
        size: "960x544".into(),
        first_frame: None,
        last_frame: None,
    };
    let error = full.start_video(&request).await.unwrap_err();
    assert!(matches!(error, GenError::Busy { retry_after_s: 60 }), "{error}");
    let (failed, _) =
        provider(|_| r#"{"id":"video-1","status":"failed","error":{"message":"no GPU room"}}"#.into_response()).await;
    let error = failed.start_video(&request).await.unwrap_err();
    assert_eq!(error.to_string(), "Hearth could not make the video: no GPU room.");
}

#[test]
fn hearths_own_addresses_bring_the_picture_and_chat_servers() {
    for (gateway, swap, chat) in [
        ("http://hearth-gateway:8000/", "http://hearth-swap:8080", "http://vllm-glimmer-gptq:8000"),
        ("http://127.0.0.1:8032", "http://127.0.0.1:8031", "http://127.0.0.1:8018"),
        ("http://localhost:8032/v1", "http://localhost:8031", "http://localhost:8018"),
    ] {
        let config = HearthConfig::new(gateway, "k");
        assert_eq!((config.swap_url.as_deref(), config.chat_url.as_deref()), (Some(swap), Some(chat)), "{gateway}");
    }
    let elsewhere = HearthConfig::new("https://hearth.example/gateway", "k");
    assert_eq!((elsewhere.swap_url, elsewhere.chat_url), (None, None));
}

#[test]
fn quoted_server_text_loses_its_control_characters() {
    assert_eq!(http::one_line("no\u{1b}[31m\r\nweights\u{0}."), "no [31m weights");
}

#[tokio::test]
async fn the_last_frame_is_a_second_part_only_when_there_is_one() {
    let (hearth, log) = provider(|_| r#"{"id":"video-1","status":"queued"}"#.into_response()).await;
    let frame = Picture { bytes: PNG.to_vec(), content_type: "image/png".into() };
    let mut request = VideoRequest {
        model: "m".into(),
        prompt: "p".into(),
        seconds: 5.0,
        size: "960x544".into(),
        first_frame: Some(frame.clone()),
        last_frame: None,
    };
    hearth.start_video(&request).await.unwrap();
    request.last_frame = Some(frame);
    hearth.start_video(&request).await.unwrap();
    let sent: Vec<bool> =
        log.lock().unwrap().iter().map(|s| s.body.contains("name=\"last_frame_reference\"")).collect();
    assert_eq!(sent, [false, true]);
}

/// A chat server for a model that takes no pictures.
fn text_only(seen: &Seen) -> axum::response::Response {
    if seen.body.contains("image_url") {
        (StatusCode::BAD_REQUEST, r#"{"error":{"message":"glimmer is not a multimodal model"}}"#).into_response()
    } else {
        r#"{"choices":[{"message":{"content":"a better prompt"}}]}"#.into_response()
    }
}

fn shown() -> [Shown; 1] {
    [Shown { label: "Before:", picture: Picture { bytes: PNG.to_vec(), content_type: "image/png".into() } }]
}

#[tokio::test]
async fn pictures_go_to_the_chat_model_beside_the_words() {
    let (hearth, log) = provider(hearth).await;
    hearth.rewrite("glimmer", "system", "user", &shown()).await.unwrap();
    let body: serde_json::Value = serde_json::from_str(&log.lock().unwrap()[0].body).unwrap();
    let content = &body["messages"][1]["content"];
    assert_eq!((content[0]["text"].as_str(), content[1]["text"].as_str()), (Some("user"), Some("Before:")));
    let url = content[2]["image_url"]["url"].as_str().unwrap();
    assert!(url.starts_with("data:image/png;base64,iVBOR"), "{url}");
}

#[tokio::test]
async fn a_chat_model_that_takes_no_pictures_is_asked_again_with_words_only() {
    let (hearth, log) = provider(text_only).await;
    assert_eq!(hearth.rewrite("glimmer", "system", "user", &shown()).await.unwrap(), "a better prompt");
    let bodies: Vec<bool> = log.lock().unwrap().iter().map(|s| s.body.contains("image_url")).collect();
    assert_eq!(bodies, [true, false]);
}
