//! Builds the router: auth, `/api`, the engine proxy, `/openapi.json` and the static page.
//!
//! # Merging a domain crate
//!
//! Each later crate exposes `pub fn router<S>() -> utoipa_axum::router::OpenApiRouter<S>` (bounds as described in
//! [`crate::state`]) and is merged with one line at the marked place in [`api_routes`], so its routes sit behind the
//! session check and its paths land in `openapi.json`. A crate whose routes do their own authentication (the Open
//! `WebUI` tool server) is merged at the second marked place, outside the session check.

use std::sync::Arc;

use axum::Router;
use axum::http::header;
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{any, get};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::AppState;
use crate::{api, auth, proxy, trace};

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
    )
)]
struct ApiDoc;

/// Routes that need a session (or, under `/api`, the internal API token).
fn api_routes() -> OpenApiRouter<AppState> {
    api::router()
    // ---- Domain crates: one merge per crate, added at merge time. ----
    // .merge(cutroom_suite::router())
    // .merge(cutroom_gen::router())
    // .merge(crate::exports::router())
    // ---- end of domain crates ----
}

/// Routes that answer without a session.
fn public_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(auth::login))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::session))
        .routes(routes!(api::status::healthz))
    // ---- Crates with their own authentication (the Open WebUI tool server): merge here. ----
    // .merge(cutroom_tools::router())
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
    let index = state.config.static_dir.join("index.html");
    let page = ServeDir::new(&state.config.static_dir).fallback(ServeFile::new(index));
    Router::new()
        .merge(public)
        .merge(api.route_layer(session))
        .merge(engine)
        .route(
            "/openapi.json",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], (*doc).clone()).into_response() }),
        )
        .fallback_service(page)
        .layer(middleware::from_fn_with_state(state.clone(), auth::desktop_access))
        .layer(middleware::from_fn(auth::refuse_foreign_origin))
        .layer(TraceLayer::new_for_http().make_span_with(trace::request_span::<axum::body::Body>))
        .with_state(state)
}
