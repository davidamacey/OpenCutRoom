//! The Content Security Policy of every answer.
//!
//! The page is `SvelteKit`'s static output (adapter-static): its HTML holds one inline bootstrap script per page, so
//! `script-src` lists the SHA-256 of each inline script found in the built HTML at start, and no `'unsafe-inline'`
//! (CSP Level 3 hash sources, <https://www.w3.org/TR/CSP3/#grammardef-hash-source>; `SvelteKit` documents the same
//! hash approach for pre-rendered pages, <https://svelte.dev/docs/kit/configuration#csp>). Media and frames come as
//! `blob:` URLs; the engine `WebSocket` is same-origin (`'self'` covers `ws:`/`wss:` to this host in CSP Level 3).
//! The page's policy goes on HTML answers. Every other answer gets one that loads and runs nothing: an SVG or XML
//! file (a library thumbnail, say) opened by itself is a document of this origin. A browser ignores it on the files a
//! page loads. A worker script would take its policy from its own answer; the page has none.

use std::path::Path;

use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use base64::Engine as _;
use sha2::{Digest, Sha256};

/// Most HTML files read for hashes.
const HTML_MAX: usize = 500;
/// Largest HTML file read.
const HTML_BYTES: u64 = 4 * 1024 * 1024;
/// The policy of an answer that is not a page.
const INERT: &str = "default-src 'none'; sandbox";

/// The SHA-256 source (`'sha256-...'`) of each inline script in `html`; scripts with `src` are skipped.
fn inline_script_hashes(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start..];
        let Some(open_end) = after.find('>') else { break };
        let tag = &after[..open_end];
        let body = &after[open_end + 1..];
        let Some(close) = body.find("</script>") else { break };
        if !tag.contains(" src=") {
            let digest = Sha256::digest(&body.as_bytes()[..close]);
            out.push(format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(digest)));
        }
        rest = &body[close + "</script>".len()..];
    }
    out
}

/// Every `.html` file under `dir`, at most [`HTML_MAX`].
fn html_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if out.len() >= HTML_MAX {
            return;
        }
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => html_files(&path, out),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|e| e == "html") => out.push(path),
            _ => {}
        }
    }
}

/// The policy for the page built in `static_dir`. Blocking: reads the HTML files once at start.
#[must_use]
pub fn policy(static_dir: &Path) -> HeaderValue {
    let mut files = Vec::new();
    html_files(static_dir, &mut files);
    let mut hashes: Vec<String> = files
        .iter()
        .filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() <= HTML_BYTES))
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .flat_map(|html| inline_script_hashes(&html))
        .collect();
    hashes.sort();
    hashes.dedup();
    let scripts = std::iter::once("'self'".to_owned()).chain(hashes).collect::<Vec<_>>().join(" ");
    let text = format!(
        "default-src 'self'; script-src {scripts}; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; \
         media-src 'self' blob:; connect-src 'self'; font-src 'self' data:; worker-src 'self' blob:; \
         object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"
    );
    HeaderValue::from_str(&text).unwrap_or_else(|_| HeaderValue::from_static("default-src 'self'"))
}

/// Adds the page's policy to HTML answers and [`INERT`] to the others.
pub async fn csp(policy: HeaderValue, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    // A 304 names no type, and a browser puts its headers on the copy it holds: the page would be locked.
    if response.status() == StatusCode::NOT_MODIFIED {
        return response;
    }
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if html {
        response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
    } else {
        // Appended: a browser holds an answer to every policy on it, so one the engine set still counts.
        response.headers_mut().append(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(INERT));
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    /// The policies on an answer of this status and type, with the page policy `page` in the layer.
    async fn policies(status: StatusCode, kind: Option<&'static str>, own: Option<&'static str>) -> Vec<String> {
        let answer = move || async move {
            let mut response = Response::builder().status(status);
            if let Some(kind) = kind {
                response = response.header(header::CONTENT_TYPE, kind);
            }
            if let Some(own) = own {
                response = response.header(header::CONTENT_SECURITY_POLICY, own);
            }
            response.body(Body::empty()).unwrap()
        };
        let page = HeaderValue::from_static("page");
        let app = axum::Router::new()
            .route("/", get(answer))
            .layer(axum::middleware::from_fn(move |request, next| csp(page.clone(), request, next)));
        let response = app.oneshot(Request::get("/").body(Body::empty()).unwrap()).await.unwrap();
        let all = response.headers().get_all(header::CONTENT_SECURITY_POLICY);
        all.iter().map(|v| v.to_str().unwrap().to_owned()).collect()
    }

    #[tokio::test]
    async fn an_answer_that_is_not_a_page_runs_nothing() {
        for kind in
            [Some("image/svg+xml"), Some("application/xhtml+xml"), Some("text/xml"), Some("application/json"), None]
        {
            assert_eq!(policies(StatusCode::OK, kind, None).await, [INERT], "{kind:?}");
        }
        assert_eq!(policies(StatusCode::NOT_FOUND, Some("text/plain"), None).await, [INERT]);
        // A policy the engine set stays beside ours: a browser holds the answer to both.
        assert_eq!(policies(StatusCode::OK, Some("image/png"), Some("sandbox")).await, ["sandbox", INERT]);
    }

    #[tokio::test]
    async fn the_page_and_a_not_modified_answer_are_not_locked() {
        assert_eq!(policies(StatusCode::OK, Some("text/html; charset=utf-8"), None).await, ["page"]);
        // A browser puts a 304's headers on the page it already holds, and a 304 names no type.
        assert_eq!(policies(StatusCode::NOT_MODIFIED, None, None).await, Vec::<String>::new());
    }

    #[test]
    fn inline_scripts_are_hashed_and_external_ones_are_not() {
        let html = r#"<script type="module" src="/_app/start.js"></script><script>
				{ __sveltekit_1 = { base: "" }; }
			</script><p>x</p><script>a()</script>"#;
        let hashes = inline_script_hashes(html);
        assert_eq!(hashes.len(), 2);
        let digest = Sha256::digest(b"a()");
        assert_eq!(hashes[1], format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(digest)));
    }

    #[test]
    fn the_policy_lists_the_page_hashes_and_no_inline_scripts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<script>boot()</script>").unwrap();
        std::fs::create_dir_all(dir.path().join("p")).unwrap();
        std::fs::write(dir.path().join("p/index.html"), "<script>other()</script>").unwrap();
        let text = policy(dir.path()).to_str().unwrap().to_owned();
        assert_eq!(text.matches("'sha256-").count(), 2, "{text}");
        let scripts = text.split("script-src").nth(1).unwrap().split(';').next().unwrap();
        assert!(!scripts.contains("unsafe"), "{scripts}");
        assert!(text.contains("media-src 'self' blob:"));
        assert!(text.contains("frame-ancestors 'none'"));
    }
}
