//! Hearing a sound before adding it. The page may load sound from this server only (its Content-Security-Policy), so
//! the library's preview comes through here: from the libraries' own file servers over https, nowhere else, with the
//! proxy of the environment ([`cutroom_core::net`]) and nothing that says who listens.

use std::time::Duration;

use axum::{
    body::Body,
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::Response,
};
use cutroom_core::net;
use reqwest::{Client, Url};

use crate::error::GenError;

/// Where the libraries keep their files: Freesound, Jamendo and Wikimedia Commons, as `OpenSoundRoom` has it
/// (`library/openverse.py`, `FILE_HOSTS`).
const FILE_HOSTS: [&str; 3] = ["freesound.org", "jamendo.com", "wikimedia.org"];
/// Any address that is not at home, so that the client is one that takes the proxy.
const OUTSIDE: &str = "https://freesound.org";
/// Wikimedia refuses a request without one. It names neither this app nor its owner.
const AGENT: &str = "audio-preview/1.0";
const CONNECT: Duration = Duration::from_secs(5);
/// The longest silence of a server; the whole answer may take as long as somebody listens.
const SILENCE: Duration = Duration::from_secs(30);
const MAX_MOVES: usize = 3;
/// The service imports no larger file either.
const MAX_BYTES: u64 = 200_000_000;
const PASSED_ON: [HeaderName; 3] = [header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES];

/// Fetches previews. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Previews {
    client: Client,
    allowed: fn(&Url) -> bool,
}

/// A file server of the libraries, over https at its usual port.
fn at_a_library(url: &Url) -> bool {
    let named =
        |host: &str| FILE_HOSTS.iter().any(|h| host.strip_suffix(h).is_some_and(|r| r.is_empty() || r.ends_with('.')));
    url.scheme() == "https" && url.port().is_none() && url.host_str().is_some_and(named)
}

/// The type to answer with: sound, or nothing. Wikimedia names an Ogg file `application/ogg`.
fn sound_type(given: Option<&HeaderValue>) -> Option<HeaderValue> {
    let given = given?.to_str().ok()?.to_ascii_lowercase();
    match given.split(';').next()?.trim() {
        "application/ogg" => Some(HeaderValue::from_static("audio/ogg")),
        kind if kind.starts_with("audio/") => HeaderValue::from_str(kind).ok(),
        _ => None,
    }
}

fn failed(why: &str) -> GenError {
    GenError::Upstream(format!("The preview could not be played: {why}."))
}

impl Previews {
    /// A client for the libraries' file servers.
    ///
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new() -> Result<Self, GenError> {
        Self::at(OUTSIDE, at_a_library)
    }

    fn at(address: &str, allowed: fn(&Url) -> bool) -> Result<Self, GenError> {
        let client = net::client_builder(address).user_agent(AGENT).connect_timeout(CONNECT).read_timeout(SILENCE);
        Ok(Self { client: client.build().map_err(|_| failed("the client could not start"))?, allowed })
    }

    /// Previews from any server, for a test's fake one.
    #[cfg(test)]
    pub(crate) fn from_anywhere() -> Self {
        Self::at("http://127.0.0.1", |url| url.path() != "/elsewhere").unwrap()
    }

    /// The sound at `address`, or the `range` of it. Each move to another address is checked like the first.
    ///
    /// # Errors
    /// [`GenError::Invalid`] for an address that is not a library's; [`GenError::Upstream`] when there is no sound.
    pub(crate) async fn open(&self, address: &str, range: Option<&HeaderValue>) -> Result<Response, GenError> {
        let outside = || GenError::Invalid("That is not an address of a library's sound.".into());
        let mut url = Url::parse(address).map_err(|_| outside())?;
        for _ in 0..=MAX_MOVES {
            if !(self.allowed)(&url) {
                return Err(outside());
            }
            let mut request = self.client.get(url.clone());
            if let Some(range) = range {
                request = request.header(header::RANGE, range);
            }
            // The error's text holds the address, so it is not passed on.
            let reply = request.send().await.map_err(|_| failed("the library did not answer"))?;
            if !reply.status().is_redirection() {
                return pass(reply);
            }
            let to = reply.headers().get(header::LOCATION).and_then(|to| to.to_str().ok());
            url = to.and_then(|to| url.join(to).ok()).ok_or_else(|| failed("the library sent no address"))?;
        }
        Err(failed("it moved too often"))
    }
}

fn pass(reply: reqwest::Response) -> Result<Response, GenError> {
    let status = reply.status();
    if !matches!(status, StatusCode::OK | StatusCode::PARTIAL_CONTENT) {
        return Err(failed("the library does not have it now"));
    }
    let kind = sound_type(reply.headers().get(header::CONTENT_TYPE)).ok_or_else(|| failed("it is not a sound"))?;
    if reply.content_length().is_some_and(|length| length > MAX_BYTES) {
        return Err(failed("it is too large"));
    }
    let mut answer = Response::builder().status(status).header(header::CONTENT_TYPE, kind);
    for name in PASSED_ON {
        if let Some(value) = reply.headers().get(&name) {
            answer = answer.header(name, value);
        }
    }
    answer.body(Body::from_stream(reply.bytes_stream())).map_err(|_| failed("its answer is not usable"))
}

#[cfg(test)]
mod tests {
    use axum::response::IntoResponse;

    use super::*;
    use crate::testing::serve;

    #[test]
    fn only_the_libraries_own_file_servers_are_asked() {
        let allowed = |url: &str| at_a_library(&Url::parse(url).unwrap());
        for fine in [
            "https://cdn.freesound.org/previews/1/1_2-hq.mp3",
            "https://freesound.org/a",
            "https://prod-1.storage.jamendo.com/?trackid=1&format=mp31",
            "https://upload.wikimedia.org/a.ogg",
        ] {
            assert!(allowed(fine), "{fine}");
        }
        for wrong in [
            "http://cdn.freesound.org/a.mp3",
            "https://evilfreesound.org/a.mp3",
            "https://freesound.org.example.com/a.mp3",
            "https://freesound.org:8443/a.mp3",
            "https://freesound.org@127.0.0.1/a.mp3",
            "https://127.0.0.1/a.mp3",
            "file:///etc/passwd",
        ] {
            assert!(!allowed(wrong), "{wrong}");
        }
    }

    #[tokio::test]
    async fn a_range_of_a_sound_is_passed_on_and_nothing_else_is() {
        let (url, log) = serve(|seen| match seen.path.as_str() {
            "/moved" => (StatusCode::FOUND, [("location", "/song.ogg")]).into_response(),
            "/away" => (StatusCode::FOUND, [("location", "/elsewhere")]).into_response(),
            "/loop" => (StatusCode::FOUND, [("location", "/loop")]).into_response(),
            "/page" => ([("content-type", "text/html")], "<script>").into_response(),
            "/gone" => StatusCode::NOT_FOUND.into_response(),
            _ => {
                let headers =
                    [("content-type", "application/ogg"), ("content-range", "bytes 0-3/9"), ("set-cookie", "a=b")];
                (StatusCode::PARTIAL_CONTENT, headers, "OggS").into_response()
            }
        })
        .await;
        let previews = Previews::from_anywhere();
        let range = HeaderValue::from_static("bytes=0-3");
        let answer = previews.open(&format!("{url}/moved"), Some(&range)).await.unwrap();
        assert_eq!(answer.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(answer.headers()["content-type"], "audio/ogg");
        assert_eq!(answer.headers()["content-range"], "bytes 0-3/9");
        assert!(answer.headers().get("set-cookie").is_none());
        assert_eq!(axum::body::to_bytes(answer.into_body(), 99).await.unwrap(), "OggS");
        for (path, code) in [
            ("/away", "invalid_request"),
            ("/loop", "generation_failed"),
            ("/page", "generation_failed"),
            ("/gone", "generation_failed"),
        ] {
            assert_eq!(previews.open(&format!("{url}{path}"), None).await.unwrap_err().code(), code, "{path}");
        }
        assert!(log.lock().unwrap().iter().all(|seen| seen.path != "/elsewhere"));
    }
}
