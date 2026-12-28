//! The routes while no adapter exists: off, with the reason, and a wrong request told apart from that.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use cutroom_core::Settings;
use serde_json::{Value, json};

use crate::app_tests::{API_TOKEN, Harness, harness};

async fn ask(h: &Harness, method: &str, path: &str, body: &Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) })
        .unwrap();
    let response = h.call(request).await;
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn requests() -> [(&'static str, Value); 2] {
    let prompt = json!({ "points": [{ "x": 0.5, "y": 0.5, "keep": true }] });
    [
        (
            "/api/projects/p1/masks/find",
            json!({ "media_id": "m1", "time_us": 0, "subjects": [{ "object": 1, "prompt": prompt }] }),
        ),
        (
            "/api/projects/p1/masks/follow",
            json!({ "clip_id": "c1", "use": "effects",
                "subjects": [{ "object": 1, "prompts": [{ "time_us": 0, "prompt": prompt }] }] }),
        ),
    ]
}

#[tokio::test]
async fn without_an_address_every_route_says_the_feature_is_off_and_why() {
    let h = harness(false).await;
    let (status, answer) = ask(&h, "GET", "/api/masks", &Value::Null).await;
    assert_eq!((status, &answer["ready"], &answer["abilities"]), (StatusCode::OK, &json!(false), &Value::Null));
    let reason = answer["reason"].as_str().unwrap().to_owned();
    assert!(reason.contains("Add its address in Settings"), "{reason}");
    for (path, body) in requests() {
        let (status, answer) = ask(&h, "POST", path, &body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}: {answer}");
        assert_eq!(answer["error"], json!({ "code": "masks_not_configured", "message": reason }), "{path}");
    }

    h.state.settings.set(Settings { masks_url: Some("http://masks:8000".into()), ..Settings::default() });
    let (_, answer) = ask(&h, "GET", "/api/masks", &Value::Null).await;
    assert_eq!(answer["ready"], json!(false));
    for (path, body) in requests() {
        let (status, refused) = ask(&h, "POST", path, &body).await;
        assert_eq!((status, &refused["error"]["code"]), (StatusCode::CONFLICT, &json!("masks_unavailable")), "{path}");
        assert_eq!(refused["error"]["message"], answer["reason"], "{path}");
    }
}

#[tokio::test]
async fn a_wrong_request_is_refused_as_one() {
    let h = harness(false).await;
    for (path, body) in requests() {
        for (field, value) in [
            ("subjects", json!([])),
            ("media_id", json!("../m1")),
            ("clip_id", json!("../c1")),
            ("branch", json!(" ")),
            ("use", json!("blur")),
            ("nope", json!(1)),
        ] {
            let mut wrong = body.clone();
            wrong[field] = value;
            let (status, answer) = ask(&h, "POST", path, &wrong).await;
            assert_eq!(
                (status, &answer["error"]["code"]),
                (StatusCode::BAD_REQUEST, &json!("bad_request")),
                "{path} {field}"
            );
        }
    }
    let (path, mut long) = requests()[1].clone();
    (long["start_us"], long["end_us"]) = (json!(0), json!(60_000_001));
    assert_eq!(ask(&h, "POST", path, &long).await.0, StatusCode::BAD_REQUEST);
}
