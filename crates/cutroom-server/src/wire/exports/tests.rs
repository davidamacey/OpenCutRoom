use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, Query};
use axum::http::{Request, StatusCode, header};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::app_tests::{API_TOKEN, Harness, harness};

/// An engine with three mixes of one shape, whose render of the `9:16` mix fails.
async fn fake_engine() -> u16 {
    let settings = json!({"width": 1920, "height": 1080, "fps": 30});
    let project = json!({"project": {"name": "Lake", "branch": "main", "settings": settings, "media": []}});
    let mixes = ["main", "9:16", "Teaser"];
    let branches: Vec<Value> = mixes.iter().map(|name| json!({"name": name, "settings": settings})).collect();
    let app = Router::new()
        .route("/api/projects/{id}", get(move || async move { Json(project) }))
        .route("/api/projects/{id}/timeline", get(|| async { Json(json!({"timeline": {"tracks": []}})) }))
        .route("/api/projects/{id}/branches", get(move || async move { Json(json!({"branches": branches})) }))
        .route(
            "/api/projects/{id}/renders",
            post(move |Query(query): Query<HashMap<String, String>>, Json(body): Json<Value>| async move {
                let state = if query.get("branch").is_some_and(|mix| mix == "9:16") { "failed" } else { "done" };
                Json(json!({"render": {"id": "r1", "version": body["version"], "state": state,
                    "error": "no space", "projectSettings": {"width": 1920, "height": 1080, "fps": 30}}}))
            }),
        )
        .route("/api/renders/{id}/file", get(|| async { "frames" }))
        .route("/api/renders/{id}/owners/{owner}", delete(|| async { StatusCode::NO_CONTENT }))
        .route(
            "/api/projects/{id}/export-reports",
            get(|Path(_): Path<String>| async { Json(json!({"exports": [{"state": "ready"}]})) }),
        );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

async fn answer(h: &Harness, request: axum::http::request::Builder, body: Body) -> (StatusCode, Value) {
    let request = request
        .header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json");
    let response = h.call(request.body(body).expect("request")).await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.expect("body");
    (status, serde_json::from_slice(&bytes).expect("json"))
}

/// The job once it has ended.
async fn ended(h: &Harness, id: &str) -> Value {
    let poll = async {
        loop {
            let (_, job) = answer(h, Request::get(format!("/api/jobs/{id}")), Body::empty()).await;
            if !matches!(job["state"].as_str(), Some("queued" | "running")) {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), poll).await.expect("the job ends")
}

#[tokio::test]
async fn three_mixes_are_three_jobs_and_one_that_fails_leaves_the_others() {
    let h = harness(false).await;
    h.engine_on(fake_engine().await);
    let mixes = [("main", "a1"), ("9:16", "b2"), ("Teaser", "c3")];
    let mixes: Vec<Value> = mixes.iter().map(|(mix, version)| json!({"mix": mix, "version": version})).collect();
    let body = json!({"quality": "high", "mixes": mixes}).to_string();

    let (status, started) = answer(&h, Request::post("/api/projects/p1/exports/film"), Body::from(body)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    let ids: Vec<&str> =
        started["jobs"].as_array().expect("jobs").iter().filter_map(|job| job["id"].as_str()).collect();
    assert_eq!(ids.len(), 3, "{started}");

    let (main, tall, teaser) = (ended(&h, ids[0]).await, ended(&h, ids[1]).await, ended(&h, ids[2]).await);
    assert_eq!([&main["state"], &tall["state"], &teaser["state"]], ["succeeded", "failed", "succeeded"]);
    assert!(main["result"]["film"].as_str().expect("film").starts_with("Lake 2"), "{main}");
    assert!(teaser["result"]["film"].as_str().expect("film").starts_with("Lake - Teaser "), "{teaser}");
    assert_eq!(main["result"]["report"], json!({"state": "ready"}));
}
