//! Log output: standard error, and a daily file in the log folder, which is all a program started from a menu, Finder
//! or Explorer has. Panics are written there too.

use std::path::Path;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt as _;

const KEPT_DAYS: usize = 7;

/// Writes every panic to the log, then lets the usual hook run.
fn log_panics() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        // Displays the message and where it happened.
        tracing::error!(thread = thread.name().unwrap_or("unnamed"), "{panic}");
        usual(panic);
    }));
}

/// Starts logging, to standard error alone when there is no folder or the file cannot be opened.
pub fn init(folder: Option<&Path>) {
    log_panics();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false);
    let file = folder.map(|folder| {
        RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("opencutroom")
            .filename_suffix("log")
            .max_log_files(KEPT_DAYS)
            .build(folder)
    });
    match file {
        Some(Ok(file)) => builder.with_writer(std::io::stderr.and(file)).init(),
        Some(Err(error)) => {
            builder.with_writer(std::io::stderr).init();
            tracing::warn!(%error, "no log file");
        }
        None => builder.with_writer(std::io::stderr).init(),
    }
}
