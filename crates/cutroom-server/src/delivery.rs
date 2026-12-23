//! How answers travel to the browser: compressed where that pays, and the page's files cached as long as they can be.
//!
//! - Compression: tower-http's `CompressionLayer` (docs.rs/tower-http/0.7.1 `compression`), brotli or gzip as the
//!   browser asks, at the library's default level (brotli 4, gzip 6). Its default predicate already skips small
//!   answers, images, gRPC and server-sent events, and every answer with a `Content-Range` or a `Content-Encoding`.
//!   Video, sound and raw bytes (renders, proxies, waveform peaks) are left alone too: they are compressed already, and
//!   a compressed stream would lose `Accept-Ranges`, which the player's seeking needs.
//! - Caching: `SvelteKit` names every file under `_app/immutable/` by its content's hash
//!   (<https://svelte.dev/docs/kit/configuration#appDir>), so a browser may keep one for good. The HTML is asked again
//!   every time (`no-cache`), so an update reaches the page on the next load.

use std::path::Path;

use axum::http::{HeaderValue, Response, header};
use tower_http::compression::predicate::{NotForContentType, Predicate};
use tower_http::compression::{CompressionLayer, DefaultPredicate};
use tower_http::services::fs::ServeFileSystemResponseBody;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeader;

/// Where `SvelteKit` puts the files whose names change with their content.
pub const IMMUTABLE_DIR: &str = "/_app/immutable";
const FOREVER: &str = "public, max-age=31536000, immutable";
const REVALIDATE: &str = "no-cache";

type HeaderFn = fn(&Response<ServeFileSystemResponseBody>) -> Option<HeaderValue>;

/// The compression of every answer, except media and raw bytes.
#[must_use]
pub fn compression() -> CompressionLayer<impl Predicate> {
    let predicate = DefaultPredicate::new()
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("audio/"))
        .and(NotForContentType::const_new("application/octet-stream"));
    CompressionLayer::new().br(true).gzip(true).compress_when(predicate)
}

fn forever(response: &Response<ServeFileSystemResponseBody>) -> Option<HeaderValue> {
    response.status().is_success().then(|| HeaderValue::from_static(FOREVER))
}

fn revalidate_html(response: &Response<ServeFileSystemResponseBody>) -> Option<HeaderValue> {
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    html.then(|| HeaderValue::from_static(REVALIDATE))
}

/// The hashed files under [`IMMUTABLE_DIR`], kept by the browser for a year; a missing one is a plain 404.
#[must_use]
pub fn immutable_files(static_dir: &Path) -> SetResponseHeader<ServeDir, HeaderFn> {
    let dir = static_dir.join(IMMUTABLE_DIR.trim_start_matches('/'));
    SetResponseHeader::overriding(ServeDir::new(dir), header::CACHE_CONTROL, forever as HeaderFn)
}

/// The rest of the page, with `index.html` for every path it does not have; HTML is checked again on every load.
#[must_use]
pub fn page_files(static_dir: &Path) -> SetResponseHeader<ServeDir<ServeFile>, HeaderFn> {
    let page = ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));
    SetResponseHeader::if_not_present(page, header::CACHE_CONTROL, revalidate_html as HeaderFn)
}
