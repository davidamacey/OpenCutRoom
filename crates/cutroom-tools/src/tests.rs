//! Route tests against the fake engine and server of [`crate::fixtures`].

use serde_json::{Value, json};
use utoipa::OpenApi;

use crate::fixtures::{ENGINE_TOKEN, job, setup, setup_with};
use crate::host::{FilmQuality, JobState, ModelChoice};
use crate::routes::ToolsApi;

/// Nothing the fake engine slipped into its answers may come out.
fn assert_clean(answer: &Value) {
    let text = answer.to_string();
    for leak in ["/srv/", "/data/", "48.85", "2.29", "gps", "\"path\"", "removeClip", "secret recipe", ENGINE_TOKEN] {
        assert!(!text.contains(leak), "{leak} is in {text}");
    }
}

#[tokio::test]
async fn no_key_or_a_wrong_key_gets_nothing() {
    let s = setup().await;
    for key in [None, Some("cutk_wrong"), Some(ENGINE_TOKEN)] {
        let (status, body) = s.call("GET", "/tools/projects", key, None).await;
        assert_eq!((status, &body["error"]["code"]), (401, &json!("unauthorized")));
    }
}

#[tokio::test]
async fn a_read_key_cannot_start_anything() {
    let s = setup().await;
    let edit = json!({"instruction": "shorter"});
    let (status, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.read), Some(edit)).await;
    assert_eq!((status, &body["error"]["code"]), (403, &json!("read_only_key")));
    let (status, _) = s.call("POST", "/tools/projects/p1/film", Some(&s.read), None).await;
    assert_eq!(status, 403);
    assert_eq!(s.world.lock().unwrap().created.len(), 0);
    assert!(s.host.films.lock().unwrap().is_empty());
}

#[tokio::test]
async fn projects_are_listed_newest_first_and_paged() {
    let s = setup().await;
    let (status, body) = s.call("GET", "/tools/projects?limit=1", Some(&s.read), None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["items"][0]["project_id"], "p2");
    assert_eq!(body["items"][0]["activity"], json!(["importing 40%"]));
    assert_eq!(body["next_cursor"], "p2");
    let (_, body) = s.call("GET", "/tools/projects?limit=1&cursor=p2", Some(&s.read), None).await;
    assert_eq!((&body["items"][0]["project_id"], &body["next_cursor"]), (&json!("p1"), &Value::Null));
    let (_, body) = s.call("GET", "/tools/projects?search=LAKE", Some(&s.read), None).await;
    assert_eq!(body["items"].as_array().map(Vec::len), Some(1));
    let (status, _) = s.call("GET", "/tools/projects?limit=51", Some(&s.read), None).await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn status_is_short_and_carries_no_paths_places_or_tokens() {
    let s = setup().await;
    {
        let mut world = s.world.lock().unwrap();
        let task = |n: usize, kind: &str, state: &str| {
            json!({"id": format!("t{n}"), "kind": kind, "state": state, "agent": "lmstudio",
                   "instruction": "history ".repeat(200), "context": {"message": "make it shorter ".repeat(50)},
                   "question": "Which song?", "createdAt": format!("2026-08-01T00:00:{n:02}Z")})
        };
        world.tasks = (0..30).map(|n| task(n, "edit", "waiting_for_user")).collect();
        world.tasks.push(task(40, "listen_check", "running"));
        world.tasks.push(task(41, "edit", "done"));
    }
    s.host.jobs.lock().unwrap().push(job("j1", "p1", JobState::Running));
    let (status, body) = s.call("GET", "/tools/projects/p1", Some(&s.read), None).await;
    assert_eq!(status, 200, "{body}");
    assert_clean(&body);
    assert_eq!(body["media"]["video"], 2);
    assert_eq!(body["media"]["missing"], 1);
    assert_eq!(body["pending_reviews"]["count"], 2);
    assert!(body["pending_reviews"]["newest"][0].as_str().unwrap().starts_with("Added music from [path]"));
    let requests = body["assistant_requests"].as_array().unwrap();
    assert_eq!(requests.len(), 10);
    assert_eq!(requests[0]["task_id"], "t29");
    assert_eq!(requests[0]["question"], "Which song?");
    assert!(requests[0]["request"].as_str().unwrap().chars().count() <= 140);
    assert!(!requests[0]["request"].as_str().unwrap().contains("history"));
    assert_eq!(body["jobs"][0]["progress_percent"], 25);
    assert_eq!(body["link"], "https://cut.example/p/p1");
}

#[tokio::test]
async fn an_unknown_or_odd_project_id_is_refused() {
    let s = setup().await;
    let (status, _) = s.call("GET", "/tools/projects/nope", Some(&s.read), None).await;
    assert_eq!(status, 404);
    let (status, body) = s.call("GET", "/tools/projects/p1%3Fview%3Dx/link", Some(&s.read), None).await;
    assert_eq!((status, &body["error"]["code"]), (400, &json!("invalid_request")), "{body}");
}

#[tokio::test]
async fn an_edit_becomes_one_engine_task_with_the_skill_and_the_projects_model() {
    let s = setup().await;
    let edit = json!({"instruction": " cut to the best part ", "skill": "/Vertical-Short", "extra": 1});
    let (status, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(edit.clone())).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!((&body["task_id"], &body["already_waiting"]), (&json!("t1"), &json!(false)));
    assert_eq!(
        s.world.lock().unwrap().created[0],
        json!({"kind": "edit", "agent": "lmstudio", "model": "glimmer",
               "instruction": "/vertical-short cut to the best part", "context": {"skillIds": ["s1"]}})
    );
    let (_, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(edit)).await;
    assert_eq!((&body["task_id"], &body["already_waiting"]), (&json!("t1"), &json!(true)));
    assert_eq!(s.world.lock().unwrap().created.len(), 1);
}

#[tokio::test]
async fn an_unknown_or_switched_off_skill_names_the_ones_there_are() {
    let s = setup().await;
    let edit = json!({"instruction": "go", "skill": "off"});
    let (status, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(edit)).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"]["message"], "There is no skill of that name. The skills are: vertical-short.");
}

#[tokio::test]
async fn a_project_without_a_model_uses_the_servers_choice_or_is_refused() {
    let s = setup().await;
    s.world.lock().unwrap().chat_model = None;
    let edit = json!({"instruction": "go"});
    let (status, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(edit.clone())).await;
    assert_eq!((status, &body["error"]["code"]), (409, &json!("no_model")));
    assert_eq!(s.world.lock().unwrap().created.len(), 0);

    let local = ModelChoice { agent: "lmstudio".into(), model: None, effort: None, service_tier: None };
    let s = setup_with(None, |host| host.default_model = Some(local)).await;
    s.world.lock().unwrap().chat_model = None;
    let (status, body) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(edit)).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(s.world.lock().unwrap().created[0]["agent"], "lmstudio");
    assert_eq!(body["link"], "/p/p1");
}

#[tokio::test]
async fn waiting_requests_are_bounded_and_so_is_the_instruction() {
    let s = setup().await;
    s.world.lock().unwrap().tasks = (0..10)
        .map(|n| {
            json!({"id": format!("t{n}"), "kind": "edit", "state": "queued", "agent": "claude",
                        "instruction": format!("job {n}"), "context": {}})
        })
        .collect();
    let (status, body) =
        s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(json!({"instruction": "x"}))).await;
    assert_eq!((status, &body["error"]["code"]), (429, &json!("too_many_waiting")));
    let long = json!({"instruction": "a".repeat(4001)});
    let (status, _) = s.call("POST", "/tools/projects/p1/edits", Some(&s.run), Some(long)).await;
    assert_eq!(status, 400);
    assert_eq!(s.world.lock().unwrap().created.len(), 0);
}

#[tokio::test]
async fn a_film_export_is_queued_once_for_the_current_version() {
    let s = setup().await;
    let (status, body) = s.call("POST", "/tools/projects/p1/film", Some(&s.run), None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["job"]["job_id"], "j-new");
    let (_, body) = s.call("POST", "/tools/projects/p1/film", Some(&s.run), Some(json!({"quality": "original"}))).await;
    assert_eq!(body["already_running"], true);
    assert_eq!(*s.host.films.lock().unwrap(), [("p1".to_owned(), "v7".to_owned(), FilmQuality::High)]);
}

#[tokio::test]
async fn a_project_with_no_video_is_not_exported() {
    let s = setup().await;
    s.world.lock().unwrap().head = None;
    let (status, _) = s.call("POST", "/tools/projects/p1/film", Some(&s.run), Some(json!({}))).await;
    assert_eq!(status, 400);
    assert!(s.host.films.lock().unwrap().is_empty());
}

#[tokio::test]
async fn exports_answer_file_names_only_and_stay_bounded() {
    let s = setup().await;
    s.host.jobs.lock().unwrap().extend((0..40).map(|n| job(&format!("j{n}"), "p1", JobState::Succeeded)));
    let (status, body) = s.call("GET", "/tools/exports", Some(&s.read), None).await;
    assert_eq!(status, 200, "{body}");
    assert_clean(&body);
    assert_eq!(body["items"].as_array().map(Vec::len), Some(10));
    assert_eq!(body["items"][0]["file"], "Lake 2026-08-02.mp4");
    let (status, _) = s.call("GET", "/tools/exports?limit=26", Some(&s.read), None).await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn a_stopped_engine_is_said_plainly() {
    let s = setup_with(None, |host| host.endpoint = None).await;
    let (status, body) = s.call("GET", "/tools/projects", Some(&s.read), None).await;
    assert_eq!((status, &body["error"]["code"]), (503, &json!("engine_unavailable")), "{body}");
}

#[tokio::test]
async fn runs_are_rate_limited_per_key() {
    let s = setup().await;
    let mut statuses = Vec::new();
    for _ in 0..6 {
        statuses.push(s.call("POST", "/tools/projects/p1/film", Some(&s.run), None).await.0);
    }
    assert_eq!(statuses, [200, 200, 200, 200, 200, 429]);
}

#[tokio::test]
async fn the_owner_makes_lists_and_revokes_keys() {
    let s = setup().await;
    let new = json!({"name": "Open WebUI", "scope": "read+run"});
    let (status, made) = s.call("POST", "/api/tools/keys", None, Some(new)).await;
    assert_eq!(status, 201, "{made}");
    let key = made["key"].as_str().unwrap().to_owned();
    assert_eq!(s.call("GET", "/tools/projects", Some(&key), None).await.0, 200);
    let (_, list) = s.call("GET", "/api/tools/keys", None, None).await;
    assert_eq!(list["items"].as_array().map(Vec::len), Some(3));
    assert!(!list.to_string().contains(&key));
    let id = made["item"]["id"].as_str().unwrap();
    assert_eq!(s.call("DELETE", &format!("/api/tools/keys/{id}"), None, None).await.0, 204);
    assert_eq!(s.call("GET", "/tools/projects", Some(&key), None).await.0, 401);
}

#[tokio::test]
async fn the_document_needs_no_key_and_matches_what_open_webui_reads() {
    let s = setup().await;
    let (status, doc) = s.call("GET", "/tools/openapi.json", None, None).await;
    assert_eq!(status, 200);
    assert_eq!(doc, serde_json::to_value(ToolsApi::openapi()).unwrap());
    let mut names = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let name = op["operationId"].as_str().unwrap();
            assert!(name.starts_with("cutroom_") && name.len() <= 64, "{name}");
            assert!(op["description"].as_str().is_some_and(|d| !d.is_empty()), "{name}");
            names.push(name.to_owned());
            // Every operation in the document is a route that answers (a bare call stops at the key check).
            let uri = format!("/tools{}", path.replace("{project_id}", "p1"));
            assert_eq!(s.call(&method.to_uppercase(), &uri, None, None).await.0, 401, "{method} {uri}");
        }
    }
    names.sort();
    assert_eq!(
        names,
        [
            "cutroom_export_film",
            "cutroom_list_projects",
            "cutroom_open_link",
            "cutroom_project_status",
            "cutroom_recent_exports",
            "cutroom_start_edit"
        ]
    );
    assert_eq!(doc["components"]["securitySchemes"]["toolKey"]["scheme"], "bearer");
    // Open WebUI copies parameter types as they are; some model servers reject a type that is a list with "null".
    assert!(no_null_in_inputs(&doc), "{doc}");
}

/// Whether nothing a model fills in (parameters and request bodies) has a nullable type.
fn no_null_in_inputs(doc: &Value) -> bool {
    let inputs = ["StartEdit", "ExportFilm"].map(|name| doc["components"]["schemas"][name].to_string());
    let parameters = doc["paths"]
        .as_object()
        .into_iter()
        .flat_map(|paths| paths.values())
        .flat_map(|item| item.as_object().into_iter().flat_map(|ops| ops.values()))
        .map(|op| op["parameters"].to_string());
    inputs.into_iter().chain(parameters).all(|schema| !schema.contains("\"null\""))
}
