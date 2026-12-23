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
    use std::sync::{Arc, Mutex, Once};

    use tracing::subscriber::DefaultGuard;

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

    /// Captures what this thread logs, at `level` and above, while the guard lives.
    ///
    /// While only one subscriber exists, `tracing-core` 0.1 decides whether a log line is wanted from the default of
    /// whichever thread runs it first, and keeps the answer for the whole process (`callsite.rs`, `Rebuilder::JustOne`):
    /// another test's thread, which has none, would switch the line off. A process-wide subscriber that wants every line
    /// and records none prevents that.
    pub(crate) fn capture(level: tracing::Level) -> (Captured, DefaultGuard) {
        static EVERY_LINE_WANTED: Once = Once::new();
        EVERY_LINE_WANTED.call_once(|| {
            // An error means one is set already, which serves as well.
            let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
        });
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_max_level(level)
            .finish();
        (captured, tracing::subscriber::set_default(subscriber))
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

    /// Another test's thread, with no log of its own, may be the first to run a log line that this thread captures.
    #[test]
    fn a_line_another_thread_wrote_first_is_still_captured() {
        fn say() {
            tracing::warn!("said by both threads");
        }
        let (log, _guard) = capture(tracing::Level::WARN);
        std::thread::spawn(say).join().unwrap();
        say();
        assert!(log.text().contains("said by both threads"), "{}", log.text());
    }

    #[test]
    fn the_query_never_reaches_the_log() {
        let (captured, _log) = capture(tracing::Level::TRACE);
        let request = Request::get("/p/1?access=abc123secret&x=1").body(()).unwrap();
        let span = request_span(&request);
        span.in_scope(|| tracing::info!("handled"));
        let log = captured.text();
        assert!(log.contains("/p/1"), "{log}");
        assert!(!log.contains("abc123secret"), "{log}");
    }
}
