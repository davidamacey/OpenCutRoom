//! Builds the router: auth, `/api`, the engine proxy, `/openapi.json`, `/licenses` and the static page.
//!
//! # Merging a domain crate
//!
//! Each later crate exposes `pub fn router<S>() -> utoipa_axum::router::OpenApiRouter<S>` (bounds as described in
//! [`crate::state`]) and is merged with one line at the marked place in `api_routes`, so its routes sit behind the
//! session check and its paths land in `openapi.json`. A crate whose routes do their own authentication (the Open
//! `WebUI` tool server) is merged at the second marked place, outside the session check.

use std::sync::Arc;

use axum::Router;
use axum::http::header;
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{any, get};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::AppState;
use crate::{api, auth, delivery, licenses, proxy, security, trace};

#[derive(OpenApi)]
#[openapi(
    info(title = "cutroom", description = "OpenCutRoom's server API. The engine's own API is under /engine."),
    tags(
        (name = "auth", description = "Sign-in"),
        (name = "status", description = "Health and reachability"),
        (name = "settings", description = "cutroom settings"),
        (name = "assistant", description = "The assistant host"),
        (name = "files", description = "Media roots, read-only"),
        (name = "jobs", description = "Long work"),
        (name = "suite", description = "The OpenProcessor library"),
        (name = "cues", description = "Editing cues from OpenTranscribe's voice context"),
        (name = "voice", description = "Narration and sound clean-up"),
        (name = "masks", description = "AI masks: find a subject and follow it"),
        (name = "gen", description = "Generation and takes"),
        (name = "exports", description = "Film export and the Final Cut handoff"),
        (name = "tools", description = "Keys for the Open WebUI tool server"),
    )
)]
struct ApiDoc;

/// Routes that need a session (or, under `/api`, the internal API token).
fn api_routes() -> OpenApiRouter<AppState> {
    api::router()
        .merge(cutroom_suite::router())
        .merge(crate::wire::music::router())
        .merge(crate::wire::music_fit::router())
        .merge(crate::wire::op_write::router())
        .merge(crate::wire::overview::router())
        .merge(crate::wire::reel::router())
        .merge(crate::wire::smooth::router())
        .merge(crate::wire::masks::router())
        .merge(cutroom_suite::cues::router())
        .merge(cutroom_suite::audio::facts::routes::router())
        .merge(cutroom_suite::voice::router())
        .merge(cutroom_gen::routes::router())
        .merge(cutroom_engine::exports::router())
        .merge(crate::scopes::router())
}

/// Routes behind the session that come as plain routers (their contract is merged in [`parts`] where one exists).
fn plain_api_routes() -> Router<AppState> {
    cutroom_tools::key_router::<AppState>()
}

/// Routes that answer without a session.
fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(auth::login))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::session))
        .routes(routes!(api::status::healthz))
}

struct Parts {
    public: Router<AppState>,
    api: Router<AppState>,
    doc: utoipa::openapi::OpenApi,
}

fn parts() -> Parts {
    let (api, api_doc) = api_routes().split_for_parts();
    let (public, mut doc) = OpenApiRouter::with_openapi(ApiDoc::openapi()).merge(public_routes()).split_for_parts();
    doc.merge(api_doc);
    doc.merge(cutroom_tools::ToolKeysApi::openapi());
    let api = api.merge(plain_api_routes());
    // The tool server checks its own keys (`Authorization: Bearer ct_...`), so it sits outside the session.
    let public = public.merge(cutroom_tools::router::<AppState>());
    env!("CARGO_PKG_VERSION").clone_into(&mut doc.info.version);
    Parts { public, api, doc }
}

/// The `OpenAPI` document of every `cutroom` route, as committed in `crates/cutroom-server/openapi.json`.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    parts().doc
}

/// The whole application.
pub fn build(state: AppState) -> Router {
    let Parts { public, api, doc } = parts();
    let doc = Arc::new(doc.to_pretty_json().unwrap_or_default());
    let session = middleware::from_fn_with_state(state.clone(), auth::require_session);
    let engine = Router::new()
        .route("/engine/ws", get(proxy::engine_ws))
        .route("/engine/ws/{*rest}", get(proxy::engine_ws))
        .route("/engine/{*rest}", any(proxy::engine_http))
        .route_layer(session.clone());
    let policy = security::policy(&state.config.static_dir);
    Router::new()
        .merge(public)
        .merge(api.route_layer(session))
        .merge(engine)
        .merge(licenses::router(&state.config.licenses_dir()))
        .route(
            "/openapi.json",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], (*doc).clone()).into_response() }),
        )
        .nest_service(delivery::IMMUTABLE_DIR, delivery::immutable_files(&state.config.static_dir))
        .fallback_service(delivery::page_files(&state.config.static_dir))
        .layer(middleware::from_fn(move |request, next| security::csp(policy.clone(), request, next)))
        .layer(middleware::from_fn_with_state(state.clone(), auth::desktop_access))
        .layer(middleware::from_fn_with_state(state.clone(), auth::admit_gate))
        .layer(middleware::from_fn(auth::refuse_foreign_origin))
        .layer(delivery::compression())
        .layer(TraceLayer::new_for_http().make_span_with(trace::request_span::<axum::body::Body>))
        .with_state(state)
}
