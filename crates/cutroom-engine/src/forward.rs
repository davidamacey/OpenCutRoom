//! Streaming HTTP forwarding for proxies (the engine proxy in `cutroom-server`, and any loopback proxy the providers
//! module needs): header filtering by RFC 9110 §7.6.1 (hop-by-hop fields are not forwarded) and bodies streamed both
//! ways, never buffered.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderName, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Connection-specific fields a proxy must not forward.
pub const HOP_BY_HOP: [HeaderName; 8] = [
    header::CONNECTION,
    HeaderName::from_static("keep-alive"),
    header::PROXY_AUTHENTICATE,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
];

/// Copies request headers, leaving out hop-by-hop fields, `Host` and those in `drop`.
#[must_use]
pub fn request_headers(source: &HeaderMap, drop: &[HeaderName]) -> HeaderMap {
    let mut out = HeaderMap::with_capacity(source.len());
    for (name, value) in source {
        if !HOP_BY_HOP.contains(name) && name != header::HOST && !drop.contains(name) {
            out.append(name.clone(), value.clone());
        }
    }
    out
}

/// Sends a request with a streamed body.
///
/// # Errors
/// The client's error when the upstream cannot be reached or does not answer in time.
pub async fn send(
    client: &reqwest::Client,
    method: Method,
    url: &str,
    headers: HeaderMap,
    body: Body,
) -> Result<reqwest::Response, reqwest::Error> {
    client.request(method, url).headers(headers).body(reqwest::Body::wrap_stream(body.into_data_stream())).send().await
}

/// Turns an upstream answer into a streamed response, leaving out hop-by-hop fields.
#[must_use]
pub fn response(reply: reqwest::Response) -> Response {
    let mut out = Response::builder().status(reply.status());
    if let Some(headers) = out.headers_mut() {
        for (name, value) in reply.headers() {
            if !HOP_BY_HOP.contains(name) {
                headers.append(name.clone(), value.clone());
            }
        }
    }
    out.body(Body::from_stream(reply.bytes_stream())).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn drops_hop_by_hop_host_and_listed_fields() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("x"));
        h.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
        h.insert(header::COOKIE, HeaderValue::from_static("a=b"));
        h.insert(header::RANGE, HeaderValue::from_static("bytes=0-1"));
        let out = request_headers(&h, &[header::COOKIE]);
        assert_eq!(out.len(), 1);
        assert!(out.contains_key(header::RANGE));
    }
}
