//! `cutroom transcribe`: a whisper.cpp-style adapter that sends the engine's audio to the `OpenTranscribe` engine.
//!
//! The engine runs `ADAPTER -m MODEL -f INPUT.wav -ojf -of PREFIX -np -l LANG -t N (-mc 0 | --prompt TEXT) [-pp]
//! [--no-gpu]` and reads `PREFIX.json` (Scarlet `docs/transcription-models.md:25-66`,
//! `apps/server/src/transcribe/whispercpp.ts:84-92`). Here `MODEL` is `cutroom`'s 0600 config file
//! ([`AdapterConfig`]). The audio goes to `POST /v1/audio/transcriptions` as `verbose_json` with word and segment
//! times (contracts/suite.md §3); the answer (seconds) is written as whisper.cpp JSON (milliseconds), one entry per
//! segment, one token per word with a leading space.
//!
//! A named client of a shared engine has no HTTP route there, so its audio goes as a job ([`cutroom_suite::audio`]).
//! Scarlet stops an adapter with `SIGKILL`, which leaves no time to cancel a job or to remove the sound from the shared
//! folder. So the work is done by a second process ([`supervise`]) that ends itself properly once the first is gone.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_suite::audio::proto::JobResult;
use cutroom_suite::audio::{Ability, Engine, EngineConfig, EngineError, Listening};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

/// The model name for the engine's own choice.
const DEFAULT_MODEL: &str = "whisper-1";
/// Marks the second process. Only this program passes it.
const WORKER: &str = "--worker";

/// What `cutroom` writes for the adapter (the file passed as `-m`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterConfig {
    /// `OpenTranscribe` engine base URL.
    pub url: String,
    /// Its internal secret, sent as `Bearer`.
    pub key: Option<String>,
    /// Model id; default `whisper-1`.
    pub model: Option<String>,
    /// How to reach a shared engine as one of its named clients; `url` and `key` are not used then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<EngineConfig>,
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
    /// This is the process [`supervise`] started.
    pub worker: bool,
    /// The arguments as they came.
    pub given: Vec<String>,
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
    /// A job failed.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// The process that does the work failed; it said why.
    #[error("the transcription stopped")]
    Worker,
}

/// Parses the engine's arguments.
///
/// # Errors
/// [`TranscribeError::Args`] for an unknown flag or a missing value, input or output.
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<AdapterArgs, TranscribeError> {
    let given: Vec<String> = args.into_iter().collect();
    let mut out = AdapterArgs::default();
    let (mut input, mut output) = (None, None);
    let mut args = given.iter().cloned();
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
            WORKER => out.worker = true,
            "-ojf" | "-np" | "--no-gpu" => {}
            other => return Err(TranscribeError::Args(format!("unknown flag {other}"))),
        }
    }
    out.input = input.ok_or_else(|| TranscribeError::Args("-f INPUT.wav is required".into()))?;
    out.output_prefix = output.ok_or_else(|| TranscribeError::Args("-of PREFIX is required".into()))?;
    out.given = given;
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

/// One entry of whisper.cpp's JSON; a word is its text, start and end in seconds.
fn entry<'a>(text: &str, start: f64, end: f64, words: impl Iterator<Item = (&'a str, f64, f64)>) -> serde_json::Value {
    let token = |(word, start, end): (&str, f64, f64)| json!({ "text": format!(" {}", word.trim()), "offsets": { "from": ms(start), "to": ms(end) } });
    json!({
        "text": text,
        "offsets": { "from": ms(start), "to": ms(end) },
        "tokens": words.map(token).collect::<Vec<_>>(),
    })
}

fn whisper(language: &str, model: &str, entries: &[serde_json::Value]) -> serde_json::Value {
    let language = if language.is_empty() { "en" } else { language };
    json!({ "result": { "language": language, "model": model }, "transcription": entries })
}

/// Turns an `OpenTranscribe` `verbose_json` answer (seconds) into whisper.cpp JSON (milliseconds). A word belongs to
/// the last segment that starts at or before it.
///
/// # Errors
/// [`TranscribeError::Answer`] when the answer does not parse.
pub fn to_whisper_json(answer: &[u8], model: &str) -> Result<serde_json::Value, TranscribeError> {
    let verbose: Verbose = serde_json::from_slice(answer).map_err(|e| TranscribeError::Answer(e.to_string()))?;
    let mut words = verbose.words.iter().peekable();
    let mut entries = Vec::with_capacity(verbose.segments.len());
    for (i, segment) in verbose.segments.iter().enumerate() {
        let next_start = verbose.segments.get(i + 1).map(|s| s.start);
        let own = std::iter::from_fn(|| words.next_if(|word| next_start.is_none_or(|next| word.start < next)));
        let own = own.map(|word| (word.word.as_str(), word.start, word.end));
        entries.push(entry(&segment.text, segment.start, segment.end, own));
    }
    Ok(whisper(verbose.language.as_deref().unwrap_or_default(), model, &entries))
}

/// The same from a job's result, whose segments hold their own words.
fn job_to_whisper_json(result: &JobResult, model: &str) -> serde_json::Value {
    let entries = result.segments.iter().map(|segment| {
        let words = segment.words.iter().map(|word| (word.word.as_str(), word.start_s, word.end_s));
        entry(&segment.text, segment.start_s, segment.end_s, words)
    });
    whisper(&result.language, model, &entries.collect::<Vec<_>>())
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
    if config.named.is_some() && !args.worker {
        let program = std::env::current_exe().map_err(|e| TranscribeError::Io(e.to_string()))?;
        return supervise(&program, &args.given).await;
    }
    let model = config.model.clone().unwrap_or_else(|| DEFAULT_MODEL.to_owned());
    let report = |percent: u8| {
        if args.progress {
            eprintln!("progress = {percent}%");
        }
    };
    report(0);
    let whisper = match &config.named {
        Some(named) => by_job(named, &args, &model, &report).await?,
        None => over_http(&config, &args, &model, &report).await?,
    };
    let mut out = args.output_prefix.clone().into_os_string();
    out.push(".json");
    let text = serde_json::to_vec(&whisper).map_err(|e| TranscribeError::Answer(e.to_string()))?;
    tokio::fs::write(&out, text).await.map_err(|e| TranscribeError::Io(format!("{}: {e}", out.to_string_lossy())))?;
    report(100);
    Ok(())
}

/// Runs `program transcribe` with the arguments `given` and waits for it. Its stdin is a pipe that nothing is written
/// to: it closes when this process ends, however it ends, and that tells the other to stop.
async fn supervise(program: &Path, given: &[String]) -> Result<(), TranscribeError> {
    let mut worker = tokio::process::Command::new(program)
        .arg("transcribe")
        .args(given)
        .arg(WORKER)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| TranscribeError::Io(e.to_string()))?;
    // Taken out, or `wait` closes it.
    let _alive = worker.stdin.take();
    let status = worker.wait().await.map_err(|e| TranscribeError::Io(e.to_string()))?;
    if status.success() { Ok(()) } else { Err(TranscribeError::Worker) }
}

/// Cancels `cancel` when stdin ends. On a thread of its own: tokio's stdin would keep the process from ending.
fn stop_with_parent(cancel: CancellationToken) {
    std::thread::spawn(move || {
        let ended = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        tracing::debug!(?ended, "the process this one works for is gone");
        cancel.cancel();
    });
}

async fn by_job(
    named: &EngineConfig,
    args: &AdapterArgs,
    model: &str,
    report: &(impl Fn(u8) + Send + Sync),
) -> Result<serde_json::Value, TranscribeError> {
    let cancel = CancellationToken::new();
    stop_with_parent(cancel.clone());
    let progress = |fraction: f64, _: &str| {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 5 to 95")]
        report(fraction.mul_add(90.0, 5.0).clamp(5.0, 95.0) as u8);
    };
    let engine = Engine::connect(named).await?;
    let listening = Listening {
        wav: &args.input,
        language: args.language.as_deref(),
        prompt: args.prompt.as_deref(),
        model: Some(model).filter(|model| *model != DEFAULT_MODEL),
    };
    Ok(job_to_whisper_json(&engine.words(listening, &progress, &cancel).await?, model))
}

async fn over_http(
    config: &AdapterConfig,
    args: &AdapterArgs,
    model: &str,
    report: &(impl Fn(u8) + Send + Sync),
) -> Result<serde_json::Value, TranscribeError> {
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
        .text("model", model.to_owned())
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
    to_whisper_json(&body, model)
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

/// Whether the `OpenTranscribe` engine at `config` takes this app's audio: `GET /v1/models` answers 200 within a few
/// seconds, or, for a named client, the engine lists transcription.
pub async fn healthy(http: &Clients, config: &AdapterConfig) -> bool {
    if let Some(named) = &config.named {
        return match Engine::connect(named).await {
            Ok(engine) => engine.missing(Ability::Words).is_none_or(|why| {
                tracing::info!(%why, "the OpenTranscribe engine cannot transcribe for this client");
                false
            }),
            Err(error) => {
                tracing::info!(%error, "the OpenTranscribe engine cannot be used");
                false
            }
        };
    }
    matches!(models_status(http, config).await, Ok(status) if status.is_success())
}

#[cfg(test)]
mod tests {
    use cutroom_suite::audio::fixtures::FakeEngine;
    use cutroom_suite::audio::proto::{Segment, Word};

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
    fn a_jobs_result_reads_like_the_http_answer() {
        let word = |word: &str, start_s, end_s| Word { word: word.into(), start_s, end_s, probability: 0.9 };
        let segment = |text: &str, start_s, end_s, words| Segment { text: text.into(), start_s, end_s, words };
        let result = JobResult {
            language: "de".into(),
            segments: vec![
                segment(" hallo du", 0.0, 1.0, vec![word(" hallo", 0.0, 0.4), word(" du", 0.45, 0.9)]),
                segment(" ja", 1.2, 2.0, Vec::new()),
            ],
            ..JobResult::default()
        };
        let out = job_to_whisper_json(&result, "m");
        assert_eq!(out["result"], json!({ "language": "de", "model": "m" }));
        assert_eq!(
            out["transcription"][0]["tokens"][1],
            json!({ "text": " du", "offsets": { "from": 450, "to": 900 } })
        );
        assert_eq!(
            out["transcription"][1],
            json!({ "text": " ja", "offsets": { "from": 1200, "to": 2000 }, "tokens": [] })
        );
    }

    #[tokio::test]
    async fn a_named_client_is_healthy_when_the_engine_lists_transcription() {
        let http = Clients::build(|builder| builder).unwrap();
        let fake = FakeEngine::start(&["jobs.asr"]).unwrap();
        let named = EngineConfig { client: Some("opencutroom".into()), ..fake.config() };
        let config = AdapterConfig { url: named.http_url.clone(), key: None, model: None, named: Some(named) };
        assert!(healthy(&http, &config).await);
        fake.script().features.clear();
        assert!(!healthy(&http, &config).await);
        fake.script().secret = Some("another".into());
        assert!(!healthy(&http, &config).await);
    }

    #[test]
    fn a_config_from_before_named_clients_is_read() {
        let old: AdapterConfig = serde_json::from_str(r#"{"url":"http://e","key":"k","model":null}"#).unwrap();
        assert_eq!(old.named, None);
        assert!(!serde_json::to_string(&old).unwrap().contains("named"));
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
