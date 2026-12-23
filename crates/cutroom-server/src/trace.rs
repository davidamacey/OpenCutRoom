//! Request spans for the HTTP trace layer. Only the method and the path are recorded: a query can hold the desktop's
//! one-time `access` token or the engine's `token`, and must never reach a log.

use axum::http::Request;
use tracing::Span;

/// The span of one request: method and path, never the query.
pub fn request_span<B>(request: &Request<B>) -> Span {
    tracing::info_span!("request", method = %request.method(), path = %request.uri().path())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A log writer that keeps what it is given.
    #[derive(Clone, Default)]
    pub(crate) struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Captured {
        /// Everything written so far.
        pub(crate) fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_query_never_reaches_the_log() {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let request = Request::get("/p/1?access=abc123secret&x=1").body(()).unwrap();
            let span = request_span(&request);
            let _entered = span.enter();
            tracing::info!("handled");
        });
        let log = captured.text();
        assert!(log.contains("/p/1"), "{log}");
        assert!(!log.contains("abc123secret"), "{log}");
    }
}
