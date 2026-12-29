//! Route tests against the fake engine and server of [`crate::fixtures`].

use std::time::Duration;

use serde_json::{Value, json};
use utoipa::OpenApi;

use crate::fixtures::{ENGINE_TOKEN, job, setup, setup_with};
use crate::host::{FilmQuality, JobState, ModelChoice, ToolsHost};
use crate::keys::Scope;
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
    assert_eq!(
        body["error"]["message"],
        "There is no skill of that name. The skills are: vertical-short, prompt-reel."
    );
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
            "cutroom_create_project",
            "cutroom_export_film",
            "cutroom_find_library",
            "cutroom_list_projects",
            "cutroom_open_link",
            "cutroom_project_status",
            "cutroom_pull_items",
            "cutroom_recent_exports",
            "cutroom_start_edit",
            "cutroom_start_reel"
        ]
    );
    assert_eq!(doc["components"]["securitySchemes"]["toolKey"]["scheme"], "bearer");
    // Open WebUI copies parameter types as they are; some model servers reject a type that is a list with "null".
    assert!(no_null_in_inputs(&doc), "{doc}");
}

#[tokio::test]
async fn a_read_key_cannot_make_find_pull_or_start_a_reel() {
    let s = setup().await;
    let calls = [
        ("POST", "/tools/projects", Some(json!({"name": "Lake", "request_id": "request-1"}))),
        ("GET", "/tools/library?search=lake", None),
        ("POST", "/tools/projects/p1/pull", Some(json!({"ids": ["a1"], "request_id": "request-1"}))),
        ("POST", "/tools/projects/p1/reel", Some(json!({"instruction": "a reel", "request_id": "request-1"}))),
    ];
    for (method, uri, body) in calls {
        let (status, answer) = s.call(method, uri, Some(&s.read), body).await;
        assert_eq!((status, &answer["error"]["code"]), (403, &json!("read_only_key")), "{method} {uri}");
    }
    assert!(s.world.lock().unwrap().projects_made.is_empty() && s.world.lock().unwrap().created.is_empty());
    assert!(s.host.searches.lock().unwrap().is_empty() && s.host.pulls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_repeated_request_id_makes_one_project_one_pull_and_one_reel() {
    let s = setup().await;
    let calls = [
        ("/tools/projects", json!({"name": " Lake ", "request_id": "request-new1"})),
        ("/tools/projects/p1/pull", json!({"ids": ["a1", "a2"], "request_id": "request-pull"})),
        ("/tools/projects/p1/reel", json!({"instruction": "the lake", "request_id": "request-reel"})),
    ];
    for (uri, body) in calls {
        // A key of its own for each, so the run limit (5 at once) is not what is tested here.
        let key = s.host.tools().keys().create(uri, Scope::ReadRun).await.unwrap().key;
        let (status, first) = s.call("POST", uri, Some(&key), Some(body.clone())).await;
        assert_eq!((status, &first["already_started"]), (200, &json!(false)), "{uri}: {first}");
        let (status, again) = s.call("POST", uri, Some(&key), Some(body)).await;
        assert_eq!((status, &again["already_started"]), (200, &json!(true)), "{uri}: {again}");
        for field in ["project_id", "job_id", "task_id"] {
            assert_eq!(first[field], again[field], "{uri}");
        }
        assert_clean(&again);
    }
    let world = s.world.lock().unwrap();
    assert_eq!(world.projects_made, [json!({"name": "Lake"})]);
    assert_eq!(world.created.len(), 1);
    assert_eq!(world.created[0]["instruction"], "/prompt-reel the lake");
    assert_eq!(*s.host.pulls.lock().unwrap(), [("p1".to_owned(), None, vec!["a1".to_owned(), "a2".to_owned()])]);
}

/// A client that disconnects makes axum drop the handler, and its future with it.
#[tokio::test]
async fn a_start_whose_client_left_is_not_made_again_by_its_repeat() {
    let s = setup().await;
    let calls = [
        ("/tools/projects/p1/pull", json!({"ids": ["a1"], "request_id": "request-pull"}), "already_started"),
        ("/tools/projects/p1/film", json!({}), "already_running"),
    ];
    let asked = || s.host.pulls.lock().unwrap().len() + s.host.films.lock().unwrap().len();
    for (n, (uri, body, again)) in calls.into_iter().enumerate() {
        let starts = s.host.starts.write().await;
        let started = async {
            while asked() == n {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            answer = s.call("POST", uri, Some(&s.run), Some(body.clone())) => panic!("{uri} answered {answer:?}"),
            waited = tokio::time::timeout(Duration::from_secs(20), started) => waited.expect("nothing was started"),
        }
        drop(starts);
        let (status, answer) = s.call("POST", uri, Some(&s.run), Some(body)).await;
        assert_eq!((status, &answer[again]), (200, &json!(true)), "{uri}: {answer}");
        assert_eq!(asked(), n + 1, "{uri} was started twice");
    }
}

#[tokio::test]
async fn a_request_id_used_for_something_else_is_refused() {
    let s = setup().await;
    let first = json!({"name": "Lake", "request_id": "request-new1"});
    assert_eq!(s.call("POST", "/tools/projects", Some(&s.run), Some(first)).await.0, 200);
    let other = json!({"name": "Hills", "request_id": "request-new1"});
    let (status, body) = s.call("POST", "/tools/projects", Some(&s.run), Some(other)).await;
    assert_eq!((status, &body["error"]["code"]), (400, &json!("invalid_request")), "{body}");
    for id in ["short", "has space in it", &"x".repeat(65)] {
        let bad = json!({"name": "Lake", "request_id": id});
        assert_eq!(s.call("POST", "/tools/projects", Some(&s.run), Some(bad)).await.0, 400, "{id}");
    }
    assert_eq!(s.world.lock().unwrap().projects_made.len(), 1);
}

#[tokio::test]
async fn a_pull_takes_1_to_20_ids_of_a_project_there_is() {
    let s = setup().await;
    let ids = |n: usize| (0..n).map(|i| format!("i{i}")).collect::<Vec<_>>();
    for (n, ids) in [ids(0), ids(21), vec!["../x".to_owned()]].into_iter().enumerate() {
        let body = json!({"ids": ids, "request_id": format!("request-{n:03}")});
        assert_eq!(s.call("POST", "/tools/projects/p1/pull", Some(&s.run), Some(body)).await.0, 400, "{n}");
    }
    let body = json!({"ids": ids(20), "request_id": "request-gone"});
    assert_eq!(s.call("POST", "/tools/projects/nope/pull", Some(&s.run), Some(body)).await.0, 404);
    assert!(s.host.pulls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_library_answers_names_and_dates_only() {
    let s = setup().await;
    let (status, body) =
        s.call("GET", "/tools/library?search=lake&from=2026-07-01&to=2026-07-31", Some(&s.run), None).await;
    assert_eq!(status, 200, "{body}");
    assert_clean(&body);
    assert_eq!(body["library"], "family");
    assert_eq!(body["items"][0], json!({"id": "a1", "name": "lake.mp4", "date": "2026-07-01T10:00:00"}));
    assert_eq!(s.host.searches.lock().unwrap()[0].limit, 20);
    for bad in ["", "?search=%20", "?search=x&limit=21", "?from=July"] {
        assert_eq!(s.call("GET", &format!("/tools/library{bad}"), Some(&s.run), None).await.0, 400, "{bad}");
    }
}

#[tokio::test]
async fn a_reel_waits_for_the_pull_to_finish() {
    let s = setup().await;
    let mut pulling = job("j1", "p1", JobState::Running);
    pulling.kind = "op_pull".into();
    s.host.jobs.lock().unwrap().push(pulling);
    let body = json!({"instruction": "the lake", "request_id": "request-reel"});
    let (status, answer) = s.call("POST", "/tools/projects/p1/reel", Some(&s.run), Some(body.clone())).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")), "{answer}");
    s.host.jobs.lock().unwrap().clear();
    assert_eq!(s.call("POST", "/tools/projects/p1/reel", Some(&s.run), Some(body)).await.0, 200);
}

/// Whether nothing a model fills in (parameters and request bodies) has a nullable type.
fn no_null_in_inputs(doc: &Value) -> bool {
    let inputs = ["StartEdit", "ExportFilm", "NewProject", "PullItems", "StartReel"]
        .map(|name| doc["components"]["schemas"][name].to_string());
    let parameters = doc["paths"]
        .as_object()
        .into_iter()
        .flat_map(|paths| paths.values())
        .flat_map(|item| item.as_object().into_iter().flat_map(|ops| ops.values()))
        .map(|op| op["parameters"].to_string());
    inputs.into_iter().chain(parameters).all(|schema| !schema.contains("\"null\""))
}
