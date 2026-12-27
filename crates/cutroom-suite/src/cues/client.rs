//! A read-only client for the `OpenTranscribe` backend's voice context, with a service token (`media:read`).
//!
//! Bounded on every side: connect and request timeouts, no redirects and no proxy (the token goes to one address
//! only), a size cap on each answer, and a page bound on each list.

use std::fmt;
use std::time::Duration;

use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use uuid::Uuid;

use super::CueError;
use super::model::Read;
use super::wire::{SegmentsPage, VoiceEventPage};
use cutroom_core::net::client_builder;

const CONNECT: Duration = Duration::from_secs(5);
const REQUEST: Duration = Duration::from_secs(30);
const MAX_BODY: usize = 32 * 1024 * 1024;
/// `OpenTranscribe`'s largest event page (`MAX_EVENT_PAGE`).
const EVENT_PAGE: u32 = 500;
/// `OpenTranscribe`'s largest segment page (`MAX_SEGMENT_PAGE_SIZE`).
const SEGMENT_PAGE: u32 = 2000;
/// Most event pages read for one file (10 000 events).
pub const MAX_EVENT_PAGES: usize = 20;
/// Most segment pages read for one file (20 000 segments).
pub const MAX_SEGMENT_PAGES: usize = 10;

/// A client for one `OpenTranscribe` backend. Cheap to clone.
#[derive(Clone)]
pub struct TranscribeBackend {
    http: Client,
    base: Url,
    token: String,
}

impl fmt::Debug for TranscribeBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TranscribeBackend").field("base", &self.base.as_str()).finish_non_exhaustive()
    }
}

impl TranscribeBackend {
    /// A client for `base_url` sending `token` as `Authorization: Bearer`.
    ///
    /// # Errors
    /// [`CueError::BadBaseUrl`] when the address is not an http(s) URL; [`CueError::Transport`] when no client can
    /// be built.
    pub fn new(base_url: &str, token: &str) -> Result<Self, CueError> {
        let mut base = Url::parse(base_url.trim()).map_err(|_| CueError::BadBaseUrl)?;
        if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() {
            return Err(CueError::BadBaseUrl);
        }
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        let http = client_builder(base.as_str())
            .connect_timeout(CONNECT)
            .timeout(REQUEST)
            .build()
            .map_err(CueError::Transport)?;
        Ok(Self { http, base, token: token.trim().to_owned() })
    }

    /// Everything the cues need from one file: its sound events (dismissed ones left out) and its segments' voice,
    /// each up to its page bound. Stops at the first page that says redaction is pending.
    ///
    /// # Errors
    /// [`CueError`] for a refused token, a missing file, a failed call or an unreadable answer.
    pub async fn read(&self, file: Uuid) -> Result<Read, CueError> {
        let mut read = Read::default();
        let mut cursor: Option<String> = None;
        for page in 0.. {
            if page == MAX_EVENT_PAGES {
                read.truncated = true;
                break;
            }
            let mut query = vec![("limit", EVENT_PAGE.to_string())];
            query.extend(cursor.take().map(|c| ("cursor", c)));
            let got: VoiceEventPage = self.get(&format!("api/files/{file}/voice-events"), &query).await?;
            let (pending, next) = (got.redaction_pending, got.next_cursor.clone());
            read.events.push(got);
            if pending {
                return Ok(read);
            }
            match next {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        let mut cursor: Option<String> = None;
        for page in 0.. {
            if page == MAX_SEGMENT_PAGES {
                read.truncated = true;
                break;
            }
            let mut query = vec![("segment_limit", SEGMENT_PAGE.to_string()), ("include", "voice".to_owned())];
            query.extend(cursor.take().map(|c| ("segment_cursor", c)));
            let got: SegmentsPage = self.get(&format!("api/files/{file}/segments"), &query).await?;
            let (pending, next) = (got.redaction_pending, got.next_segment_cursor.clone());
            read.segments.push(got);
            if pending {
                return Ok(read);
            }
            match next {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        Ok(read)
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T, CueError> {
        let mut url = self.base.join(path).map_err(|_| CueError::BadBaseUrl)?;
        url.query_pairs_mut().extend_pairs(query);
        let mut response = self.http.get(url).bearer_auth(&self.token).send().await.map_err(CueError::Transport)?;
        match response.status() {
            s if s.is_success() => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(CueError::Refused),
            StatusCode::NOT_FOUND => return Err(CueError::NoFile),
            other => return Err(CueError::Upstream(other.as_u16())),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(CueError::Transport)? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(CueError::BadAnswer);
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| CueError::BadAnswer)
    }
}
