//! `cutroom transcribe`: a whisper.cpp-style adapter that sends the engine's audio to the `OpenTranscribe` engine.
//!
//! The engine runs `ADAPTER -m MODEL -f INPUT.wav -ojf -of PREFIX -np -l LANG -t N (-mc 0 | --prompt TEXT) [-pp]
//! [--no-gpu]` and reads `PREFIX.json` (Scarlet `docs/transcription-models.md:25-66`,
//! `apps/server/src/transcribe/whispercpp.ts:84-92`). Here `MODEL` is `cutroom`'s 0600 config file
//! ([`AdapterConfig`]). The audio goes to `POST /v1/audio/transcriptions` as `verbose_json` with word and segment
//! times (contracts/suite.md §3); the answer (seconds) is written as whisper.cpp JSON (milliseconds), one entry per
//! segment, one token per word with a leading space.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cutroom_core::net::Clients;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// What `cutroom` writes for the adapter (the file passed as `-m`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterConfig {
    /// `OpenTranscribe` engine base URL.
    pub url: String,
    /// Its internal secret, sent as `Bearer`.
    pub key: Option<String>,
    /// Model id; default `whisper-1`.
    pub model: Option<String>,
}

/// The engine's arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterArgs {
    /// `-m`: the config file.
    pub config: Option<PathBuf>,
    /// `-f`: the 16 kHz mono WAV.
    pub input: PathBuf,
    /// `-of`: output prefix; the answer goes to `<prefix>.json`.
    pub output_prefix: PathBuf,
    /// `-l`: language, or `auto`.
    pub language: Option<String>,
    /// `--prompt`: text for a dialogue re-read.
    pub prompt: Option<String>,
    /// `-pp`: print `progress = N%` to stderr.
    pub progress: bool,
}

/// Why the adapter failed (printed to stderr; the engine shows it).
#[derive(Debug, thiserror::Error)]
pub enum TranscribeError {
    /// The arguments are not what the engine sends.
    #[error("bad arguments: {0}")]
    Args(String),
    /// The config file is missing or wrong.
    #[error("transcription is not set up in OpenCutRoom ({0})")]
    Config(String),
    /// The request failed.
    #[error("the OpenTranscribe engine did not answer: {0}")]
    Http(#[from] reqwest::Error),
    /// The engine answered with an error.
    #[error("the OpenTranscribe engine refused ({status}): {message}")]
    Refused {
        /// HTTP status.
        status: u16,
        /// Its message.
        message: String,
    },
    /// The answer did not have the expected shape.
    #[error("the OpenTranscribe answer did not parse: {0}")]
    Answer(String),
    /// A file could not be read or written.
    #[error("{0}")]
    Io(String),
}

/// Parses the engine's arguments.
///
/// # Errors
/// [`TranscribeError::Args`] for an unknown flag or a missing value, input or output.
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<AdapterArgs, TranscribeError> {
    let mut out = AdapterArgs::default();
    let (mut input, mut output) = (None, None);
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| TranscribeError::Args(format!("{flag} needs a value")));
        match flag.as_str() {
            "-m" => out.config = Some(value()?.into()),
            "-f" => input = Some(PathBuf::from(value()?)),
            "-of" => output = Some(PathBuf::from(value()?)),
            "-l" => out.language = Some(value()?).filter(|l| l != "auto"),
            "--prompt" => out.prompt = Some(value()?),
            "-t" | "-mc" => {
                value()?;
            }
            "-pp" => out.progress = true,
            "-ojf" | "-np" | "--no-gpu" => {}
            other => return Err(TranscribeError::Args(format!("unknown flag {other}"))),
        }
    }
    out.input = input.ok_or_else(|| TranscribeError::Args("-f INPUT.wav is required".into()))?;
    out.output_prefix = output.ok_or_else(|| TranscribeError::Args("-of PREFIX is required".into()))?;
    Ok(out)
}

#[derive(Deserialize)]
struct Verbose {
    #[serde(default)]
    language: Option<String>,
    /// Required: an answer without it is not a transcript (`[]` is one, for silence).
    segments: Vec<Segment>,
    #[serde(default)]
    words: Vec<TimedWord>,
}

#[derive(Deserialize)]
struct Segment {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Deserialize)]
struct TimedWord {
    word: String,
    start: f64,
    end: f64,
}

fn ms(seconds: f64) -> i64 {
    if seconds.is_finite() && seconds > 0.0 {
        // Audio is far shorter than i64 milliseconds; the cast cannot overflow.
        #[expect(clippy::cast_possible_truncation, reason = "rounded, finite, non-negative seconds of audio")]
        let value = (seconds * 1000.0).round() as i64;
        value
    } else {
        0
    }
}

/// Turns an `OpenTranscribe` `verbose_json` answer (seconds) into whisper.cpp JSON (milliseconds). A word belongs to
/// the last segment that starts at or before it.
///
/// # Errors
/// [`TranscribeError::Answer`] when the answer does not parse.
pub fn to_whisper_json(answer: &[u8], model: &str) -> Result<serde_json::Value, TranscribeError> {
    let verbose: Verbose = serde_json::from_slice(answer).map_err(|e| TranscribeError::Answer(e.to_string()))?;
    let mut words = verbose.words.into_iter().peekable();
    let mut entries = Vec::with_capacity(verbose.segments.len());
    for (i, segment) in verbose.segments.iter().enumerate() {
        let next_start = verbose.segments.get(i + 1).map(|s| s.start);
        let mut tokens = Vec::new();
        while let Some(word) = words.peek() {
            if next_start.is_some_and(|next| word.start >= next) {
                break;
            }
            tokens.push(json!({
                "text": format!(" {}", word.word.trim()),
                "offsets": { "from": ms(word.start), "to": ms(word.end) },
            }));
            words.next();
        }
        entries.push(json!({
            "text": segment.text,
            "offsets": { "from": ms(segment.start), "to": ms(segment.end) },
            "tokens": tokens,
        }));
    }
    Ok(json!({
        "result": { "language": verbose.language.unwrap_or_else(|| "en".to_owned()), "model": model },
        "transcription": entries,
    }))
}

fn read_config(path: Option<&Path>) -> Result<AdapterConfig, TranscribeError> {
    let path = path.ok_or_else(|| TranscribeError::Config("no -m config file".into()))?;
    let text = std::fs::read(path).map_err(|e| TranscribeError::Config(format!("{}: {e}", path.display())))?;
    serde_json::from_slice(&text).map_err(|e| TranscribeError::Config(e.to_string()))
}

/// Runs one transcription as the engine asks.
///
/// # Errors
/// [`TranscribeError`].
pub async fn run(args: AdapterArgs) -> Result<(), TranscribeError> {
    let config = read_config(args.config.as_deref())?;
    let model = config.model.clone().unwrap_or_else(|| "whisper-1".to_owned());
    let report = |percent: u8| {
        if args.progress {
            eprintln!("progress = {percent}%");
        }
    };
    report(0);
    let http = cutroom_core::net::client_builder(&config.url)
        .connect_timeout(Duration::from_secs(10))
        // The engine's own deadline for a job is 6 h (contracts/suite.md §3).
        .timeout(Duration::from_secs(6 * 3600))
        .build()?;
    let file = reqwest::multipart::Part::file(&args.input)
        .await
        .map_err(|e| TranscribeError::Io(format!("{}: {e}", args.input.display())))?
        .mime_str("audio/wav")?;
    let mut form = reqwest::multipart::Form::new()
        .part("file", file)
        .text("model", model.clone())
        .text("response_format", "verbose_json")
        .text("timestamp_granularities[]", "word")
        .text("timestamp_granularities[]", "segment");
    if let Some(language) = &args.language {
        form = form.text("language", language.clone());
    }
    if let Some(prompt) = &args.prompt {
        form = form.text("prompt", prompt.clone());
    }
    let mut request =
        http.post(format!("{}/v1/audio/transcriptions", config.url.trim_end_matches('/'))).multipart(form);
    if let Some(key) = &config.key {
        request = request.bearer_auth(key);
    }
    let reply = request.send().await?;
    report(50);
    let status = reply.status();
    let body = reply.bytes().await?;
    if !status.is_success() {
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
        let message = parsed["error"]["message"].as_str().unwrap_or("no message").to_owned();
        return Err(TranscribeError::Refused { status: status.as_u16(), message });
    }
    let whisper = to_whisper_json(&body, &model)?;
    let mut out = args.output_prefix.clone().into_os_string();
    out.push(".json");
    let text = serde_json::to_vec(&whisper).map_err(|e| TranscribeError::Answer(e.to_string()))?;
    tokio::fs::write(&out, text).await.map_err(|e| TranscribeError::Io(format!("{}: {e}", out.to_string_lossy())))?;
    report(100);
    Ok(())
}

/// What the `OpenTranscribe` engine at `config` answers to `GET /v1/models`, within a few seconds. The route needs
/// the engine's secret, so a 401 means the key is wrong or missing.
///
/// # Errors
/// When there is no answer.
pub async fn models_status(http: &Clients, config: &AdapterConfig) -> Result<reqwest::StatusCode, reqwest::Error> {
    let mut request = http
        .to(&config.url)
        .get(format!("{}/v1/models", config.url.trim_end_matches('/')))
        .timeout(Duration::from_secs(5));
    if let Some(key) = &config.key {
        request = request.bearer_auth(key);
    }
    Ok(request.send().await?.status())
}

/// Whether the `OpenTranscribe` engine at `config` answers (`GET /v1/models`, 200) within a few seconds.
pub async fn healthy(http: &Clients, config: &AdapterConfig) -> bool {
    matches!(models_status(http, config).await, Ok(status) if status.is_success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<AdapterArgs, TranscribeError> {
        parse_args(list.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn parses_what_the_engine_sends() {
        let a = args(&[
            "-m", "/c.json", "-f", "/a.wav", "-ojf", "-of", "/o", "-np", "-l", "auto", "-t", "8", "-mc", "0", "-pp",
        ])
        .unwrap();
        assert_eq!(a.config, Some(PathBuf::from("/c.json")));
        assert_eq!(a.input, PathBuf::from("/a.wav"));
        assert_eq!(a.output_prefix, PathBuf::from("/o"));
        assert_eq!(a.language, None);
        assert!(a.progress);
        let b = args(&["-f", "/a.wav", "-of", "/o", "-l", "de", "--prompt", "Hi there", "--no-gpu"]).unwrap();
        assert_eq!(b.language.as_deref(), Some("de"));
        assert_eq!(b.prompt.as_deref(), Some("Hi there"));
        assert!(args(&["-f", "/a.wav", "-of", "/o", "-x"]).is_err());
        assert!(args(&["-f", "/a.wav"]).is_err());
        assert!(args(&["-f"]).is_err());
    }

    #[test]
    fn an_answer_without_segments_is_an_error_not_an_empty_transcript() {
        for answer in [r#"{"language":"en","words":[]}"#, r#"{"text":"hi there"}"#, r#"{"segments":null}"#] {
            let out = to_whisper_json(answer.as_bytes(), "m");
            assert!(matches!(out, Err(TranscribeError::Answer(_))), "{answer}: {out:?}");
        }
    }

    #[test]
    fn converts_seconds_to_whisper_milliseconds() {
        let answer = br#"{"task":"transcribe","language":"en","duration":2.0,"text":"hi there you",
            "segments":[{"id":0,"seek":0,"start":0.0,"end":1.0,"text":" hi there","speaker":"SPEAKER_00"},
                        {"id":1,"seek":100,"start":1.2,"end":2.0,"text":" you"}],
            "words":[{"word":"hi","start":0.0,"end":0.4},{"word":"there","start":0.45,"end":0.9},
                     {"word":"you","start":1.25,"end":1.8}]}"#;
        let out = to_whisper_json(answer, "whisper-1").unwrap();
        assert_eq!(out["result"]["language"], "en");
        let entries = out["transcription"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["offsets"], json!({ "from": 0, "to": 1000 }));
        assert_eq!(entries[0]["tokens"][1], json!({ "text": " there", "offsets": { "from": 450, "to": 900 } }));
        assert_eq!(entries[1]["tokens"].as_array().unwrap().len(), 1);
        assert_eq!(entries[1]["tokens"][0]["offsets"]["from"], 1250);
        let empty = to_whisper_json(br#"{"segments":[],"words":[]}"#, "m").unwrap();
        assert_eq!(empty["transcription"], json!([]));
        assert!(to_whisper_json(b"nope", "m").is_err());
    }
}
