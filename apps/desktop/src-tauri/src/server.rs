//! `cutroom`'s server inside the app: a loopback listener, a random access token, and a bounded stop.

use std::error::Error;
use std::fmt::Write as _;
use std::time::Duration;

use cutroom_core::Config;
use tauri::AppHandle;
use tauri::async_runtime::JoinHandle;
use tokio::sync::oneshot;

use crate::layout::Layout;
use crate::net;
use crate::settings::{self, Folders};

/// The port tried first; see [`net::bind_loopback`].
const PREFERRED_PORT: u16 = 45673;
/// Requests and jobs are given 10 s, then the assistant host 8 s and then the engine 15 s after each of their two stop
/// signals.
const STOP_TIMEOUT: Duration = Duration::from_secs(60);

/// The running server.
pub struct Server {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// Where the window loads the app from. Holds the access token, so it is never logged.
pub struct Address {
    /// The port on 127.0.0.1.
    pub port: u16,
    /// The first address, which trades the token for a session cookie.
    pub entry: String,
}

fn access_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().fold(String::new(), |mut hex, byte| {
        // Writing to a String cannot fail.
        let _ = write!(hex, "{byte:02x}");
        hex
    }))
}

impl Server {
    /// Starts the server. The listener is bound before this returns, so the window may load at once. A server that
    /// fails ends the app.
    pub fn start(app: &AppHandle, layout: &Layout, folders: &Folders) -> Result<(Self, Address), Box<dyn Error>> {
        let token = access_token()?;
        let config = Config::from_lookup(|key| {
            settings::value(key, layout, folders, &token, |k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        })?;
        let listener = net::bind_loopback(PREFERRED_PORT)?;
        let port = listener.local_addr()?.port();
        if port != PREFERRED_PORT {
            // Another origin for the page, so what it kept in browser storage is not seen on this start.
            tracing::warn!(port, "port {PREFERRED_PORT} is taken; the page's saved preferences will not load");
        }
        let (stop, stopped) = oneshot::channel::<()>();
        let app = app.clone();
        let task = tauri::async_runtime::spawn(async move {
            let served = match tokio::net::TcpListener::from_std(listener) {
                Ok(listener) => cutroom_server::serve(config, listener, async move {
                    // A dropped sender means the same as a sent stop.
                    let _ = stopped.await;
                })
                .await
                .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            if let Err(error) = served {
                tracing::error!(%error, "the server stopped");
                app.exit(1);
            }
        });
        let entry = format!("http://127.0.0.1:{port}/?access={token}");
        Ok((Self { stop, task }, Address { port, entry }))
    }

    /// Asks the server to stop and waits for it, for at most [`STOP_TIMEOUT`].
    pub async fn stop(self) {
        // A closed receiver means the server already ended.
        let _ = self.stop.send(());
        if tokio::time::timeout(STOP_TIMEOUT, self.task).await.is_err() {
            tracing::warn!("the server did not stop in time");
        }
    }
}
