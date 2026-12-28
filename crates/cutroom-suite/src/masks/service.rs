//! The adapter to a mask service that speaks `docs/design/13_mask_contract.md` over HTTP. Nothing past it knows how
//! the service is spoken to: an engine that takes another shape gets another [`MaskProvider`].

use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream;
use reqwest::multipart::{Form, Part};
use reqwest::{Client, RequestBuilder, Response, StatusCode, header};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{
    FindAnswer, FindRequest, FollowEvent, FollowRange, FollowRequest, FollowedSubject, MaskAbilities, MaskError,
    MaskFrame, MaskFrames, MaskProvider, MaskSubject, MaskedObject, Refusal,
};
use crate::net::remote_text;

const CONNECT: Duration = Duration::from_secs(5);
/// How long the service may take to say what it can do, and to find subjects in one picture.
const ABILITIES: Duration = Duration::from_secs(10);
const FIND: Duration = Duration::from_secs(120);
/// How long sending the video and waiting for the answer to begin may take.
const SEND: Duration = Duration::from_secs(1800);
/// The longest quiet of a follow's answer: a model may load before the first frame.
const IDLE: Duration = Duration::from_secs(300);
/// The largest JSON answer, and the longest line of a stream: a ragged mask of a large picture is under a megabyte.
const MAX_ANSWER: usize = 16 * 1024 * 1024;
/// The largest error answer read, and the most of its message passed on.
const MAX_REFUSAL: usize = 64 * 1024;
const MESSAGE_CHARS: usize = 300;
/// More frames than any range holds.
const MAX_FRAMES: u64 = 100_000;
/// When a busy service names no time.
const RETRY_AFTER_S: u32 = 10;

/// A mask service at an address. It takes no key: it runs on the user's own computer or one they name.
#[derive(Debug)]
pub struct MaskService {
    http: Client,
    base: String,
    /// The longest quiet of a follow's answer.
    idle: Duration,
}

impl MaskService {
    /// An adapter to the service at `url`.
    ///
    /// # Errors
    /// [`MaskError::NotConfigured`] when `url` is no `http` or `https` address.
    pub fn new(url: &str) -> Result<Self, MaskError> {
        let parsed = reqwest::Url::parse(url.trim()).map_err(|_| MaskError::NotConfigured)?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Err(MaskError::NotConfigured);
        }
        let base = parsed.as_str().trim_end_matches('/').to_owned();
        let http = cutroom_core::net::client_builder(&base).connect_timeout(CONNECT).build().map_err(transport)?;
        Ok(Self { http, base, idle: IDLE })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

fn transport(error: impl std::error::Error + Send + Sync + 'static) -> MaskError {
    MaskError::Transport(Box::new(error))
}

fn bad_answer(why: impl Into<String>) -> MaskError {
    MaskError::BadAnswer(why.into())
}

/// Sends a request and answers its response when it succeeded, else the service's reason.
async fn send(request: RequestBuilder, within: Duration) -> Result<Response, MaskError> {
    let response = tokio::time::timeout(within, request.send()).await.map_err(transport)?.map_err(transport)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let header = response.headers().get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()?.parse::<u32>().ok());
    let body = tokio::time::timeout(ABILITIES, read(response, MAX_REFUSAL)).await;
    let refusal = body.ok().and_then(Result::ok).and_then(|body| serde_json::from_slice::<Refusal>(&body).ok());
    let message = refusal.as_ref().map(|r| remote_text(&r.error.message, MESSAGE_CHARS)).filter(|m| !m.is_empty());
    let message = message.unwrap_or_else(|| format!("The mask service answered {}.", status.as_u16()));
    Err(match status {
        StatusCode::TOO_MANY_REQUESTS => {
            MaskError::Busy { retry_after_s: header.or(refusal.and_then(|r| r.retry_after_s)).unwrap_or(RETRY_AFTER_S) }
        }
        StatusCode::BAD_REQUEST => MaskError::BadRequest(message),
        StatusCode::CONFLICT => MaskError::Unavailable(message),
        _ => bad_answer(message),
    })
}

/// A response's body, at most `max` bytes.
async fn read(mut response: Response, max: usize) -> Result<Vec<u8>, MaskError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if body.len() + chunk.len() > max {
            return Err(bad_answer("it was too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn json<T: DeserializeOwned>(request: RequestBuilder, within: Duration) -> Result<T, MaskError> {
    let response = send(request, within).await?;
    let body = tokio::time::timeout(within, read(response, MAX_ANSWER)).await.map_err(transport)??;
    serde_json::from_slice(&body).map_err(|e| bad_answer(remote_text(&e.to_string(), MESSAGE_CHARS)))
}

/// The `request` part of a call.
fn request_part(request: &impl Serialize) -> Result<Part, MaskError> {
    let text = serde_json::to_string(request).map_err(transport)?;
    Part::text(text).mime_str("application/json").map_err(transport)
}

/// Every object asked for, in the order asked.
fn about(asked: &[u32], answered: &[MaskedObject]) -> Result<(), MaskError> {
    if asked.iter().copied().eq(answered.iter().map(|o| o.object)) {
        Ok(())
    } else {
        Err(bad_answer("it is not about the subjects asked for"))
    }
}

/// The answer of a follow as it is read.
struct Reading {
    response: Response,
    /// What is read and not yet taken, and how much of it has been searched for the end of a line.
    buffer: Vec<u8>,
    searched: usize,
    asked: Vec<u32>,
    idle: Duration,
    frames: u64,
    last_us: Option<u64>,
    /// The size of the masks seen so far.
    size: Option<(u32, u32)>,
}

impl Reading {
    /// The next line; `None` when the answer has ended.
    async fn line(&mut self) -> Result<Option<Vec<u8>>, MaskError> {
        loop {
            if let Some(end) = self.buffer[self.searched..].iter().position(|b| *b == b'\n') {
                let line = self.buffer.drain(..=self.searched + end).collect();
                self.searched = 0;
                return Ok(Some(line));
            }
            self.searched = self.buffer.len();
            let chunk = tokio::time::timeout(self.idle, self.response.chunk()).await.map_err(transport)?;
            let Some(chunk) = chunk.map_err(transport)? else { return Ok(None) };
            if self.buffer.len() + chunk.len() > MAX_ANSWER {
                return Err(bad_answer("a line was too long"));
            }
            self.buffer.extend_from_slice(&chunk);
        }
    }

    /// The next frame; `None` once the service has said that all are there.
    async fn frame(&mut self) -> Result<Option<MaskFrame>, MaskError> {
        let line = self.line().await?.ok_or_else(|| bad_answer("it ended before it said that it was done"))?;
        let event =
            serde_json::from_slice(&line).map_err(|e| bad_answer(remote_text(&e.to_string(), MESSAGE_CHARS)))?;
        match event {
            FollowEvent::Frame(frame) => {
                self.check(&frame)?;
                Ok(Some(frame))
            }
            FollowEvent::Done(done) if done.frames != self.frames => {
                Err(bad_answer(format!("it counted {} frames and sent {}", done.frames, self.frames)))
            }
            FollowEvent::Done(done) => match done.cut_short {
                Some(cut) => {
                    Err(MaskError::CutShort { at_us: cut.at_us, reason: remote_text(&cut.reason, MESSAGE_CHARS) })
                }
                None => Ok(None),
            },
        }
    }

    /// In media order, about the subjects asked, and every mask of one size.
    fn check(&mut self, frame: &MaskFrame) -> Result<(), MaskError> {
        about(&self.asked, &frame.objects)?;
        if self.last_us.is_some_and(|last| frame.time_us <= last) || self.frames >= MAX_FRAMES {
            return Err(bad_answer("its frames are not in media order"));
        }
        for seen in frame.objects.iter().filter_map(|o| o.seen.as_ref()) {
            let size = (seen.mask.width(), seen.mask.height());
            if *self.size.get_or_insert(size) != size {
                return Err(bad_answer("its masks are not all of one size"));
            }
        }
        self.last_us = Some(frame.time_us);
        self.frames += 1;
        Ok(())
    }
}

/// The frames of `reading`, ending after its first error.
fn frames(reading: Reading) -> MaskFrames {
    stream::unfold(Some(reading), |reading| async {
        let mut reading = reading?;
        match reading.frame().await {
            Ok(Some(frame)) => Some((Ok(frame), Some(reading))),
            Ok(None) => None,
            Err(error) => Some((Err(error), None)),
        }
    })
    .boxed()
}

impl MaskProvider for MaskService {
    fn abilities(&self) -> BoxFuture<'_, Result<MaskAbilities, MaskError>> {
        Box::pin(json(self.http.get(self.url("/v1/masks")), ABILITIES))
    }

    fn find<'a>(
        &'a self,
        frame: &'a [u8],
        subjects: &'a [MaskSubject],
    ) -> BoxFuture<'a, Result<Vec<MaskedObject>, MaskError>> {
        Box::pin(async move {
            let (name, kind) =
                if frame.starts_with(b"\x89PNG") { ("frame.png", "image/png") } else { ("frame.jpg", "image/jpeg") };
            let picture = Part::bytes(frame.to_vec()).file_name(name).mime_str(kind).map_err(transport)?;
            let request = FindRequest { subjects: subjects.to_vec() };
            let form = Form::new().part("request", request_part(&request)?).part("frame", picture);
            let answer: FindAnswer = json(self.http.post(self.url("/v1/masks/find")).multipart(form), FIND).await?;
            about(&subjects.iter().map(|s| s.object).collect::<Vec<_>>(), &answer.objects)?;
            Ok(answer.objects)
        })
    }

    fn follow<'a>(
        &'a self,
        file: &'a Path,
        range: FollowRange,
        subjects: &'a [FollowedSubject],
    ) -> BoxFuture<'a, Result<MaskFrames, MaskError>> {
        Box::pin(async move {
            // The file's own name stays here: it can say who or where.
            let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
            let video = Part::file(file).await?.file_name(format!("video.{extension}"));
            let request = FollowRequest { range, subjects: subjects.to_vec() };
            let form = Form::new().part("request", request_part(&request)?).part("file", video);
            let response = send(self.http.post(self.url("/v1/masks/follow")).multipart(form), SEND).await?;
            Ok(frames(Reading {
                response,
                buffer: Vec::new(),
                searched: 0,
                asked: subjects.iter().map(|s| s.object).collect(),
                idle: self.idle,
                frames: 0,
                last_us: None,
                size: None,
            }))
        })
    }
}

#[cfg(test)]
mod tests;
