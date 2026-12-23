//! `GET /licenses/*`: the licence, NOTICE and third-party licence files the build ships, read-only and without a
//! session, so anyone who uses the app can read them and find its source (AGPL-3.0 section 13). The files and their
//! `index.json` are made at build time by `scripts/licenses/third_party.sh`.

use std::path::Path;

use axum::Router;
use axum::http::{HeaderValue, header};
use axum::middleware;
use axum::response::Response;
use tower_http::services::ServeDir;

/// The static route over `dir`. Nothing but files: no listing, no index page, no fallback.
pub fn router<S: Clone + Send + Sync + 'static>(dir: &Path) -> Router<S> {
    Router::new()
        .nest_service("/licenses", ServeDir::new(dir).append_index_html_on_directories(false))
        .layer(middleware::map_response(as_text))
}

/// Every file but the JSON index is text, most without an extension (`LICENSE`, `NOTICE`), which the file server
/// would send as a download. UTF-8, because the notices name people in many languages.
async fn as_text(mut response: Response) -> Response {
    let json = response.headers().get(header::CONTENT_TYPE).is_some_and(|v| v.as_bytes() == b"application/json");
    if response.status().is_success() && !json {
        response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    }
    response
}
