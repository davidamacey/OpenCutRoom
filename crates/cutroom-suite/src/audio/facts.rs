//! What a recording sounds like, as the engine measured it: sounds, loud moments, long pauses, a voice that gets louder
//! or faster, the noise behind it, its loudness and who speaks how long. Text facts only: no model is given the sound.
//!
//! One job holds the speakers and the analysis (`SubmitRequest.analysis`), so the engine reads a recording once. Only
//! what the engine lists is asked for; a part it skips keeps its reason and the rest arrives. Speakers are numbers,
//! never names.

pub mod routes;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::abilities::{Ability, plain, reason_words};
use super::client::Engine;
use super::proto::{
    Analysis, AnalysisOptions, AnalysisSlotState, AsrFamily, AsrOptions, DiarizationOptions, ExternalTranscript,
    JobResult, ListModelSetsRequest, ModelSetState, Segment, SoundEvent, SubmitRequest, TurnVoice, Word,
};
use super::speakers::{Recording, Turn, numbered};
use super::{EngineError, Progress};
use crate::net::remote_text;
use crate::voice::extract::{self, SPEECH_HZ};

/// A gap between two words that counts as a long pause, seconds.
const LONG_PAUSE_S: f64 = 2.0;
/// How much louder than its speaker's usual a turn has to be, LU.
const LOUDER_LU: f64 = 3.0;
/// How much faster than its speaker's usual, as a share of it.
const FASTER: f64 = 1.25;
/// The shortest turn whose pace says something, seconds.
const PACE_TURN_S: f64 = 3.0;
/// The turns a speaker needs before "usual" means anything.
const PACE_TURNS: usize = 3;
/// How sure the model has to be of an emotion.
const EMOTION_SCORE: f64 = 0.5;
/// Most moments kept of one recording, the best of them.
const MOMENTS: usize = 2000;
/// Longest label kept.
const LABEL_CHARS: usize = 64;
/// Most sounds looked for at once (`AnalysisOptions.sound_prompts`), and the longest.
pub const PHRASES: usize = 16;
/// Longest sound described in words.
pub const PHRASE_CHARS: usize = 200;
/// Longest summary line of one file, the media id included.
const LINE_CHARS: usize = 99;
const SPEAKERS_LISTED: usize = 3;

/// What kind a moment is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Somebody laughs.
    Laughter,
    /// A loud sound outside speech, or a loud named sound during it.
    Loud,
    /// A long pause between two words.
    Pause,
    /// A voice louder than its speaker usually is.
    Louder,
    /// A voice faster than its speaker usually is.
    Faster,
    /// A sound asked for in words, or another the engine names.
    Sound,
    /// A guess at how a voice sounds; only when the owner allows it.
    Emotion,
}

impl Kind {
    const ALL: [Self; 7] =
        [Self::Laughter, Self::Loud, Self::Pause, Self::Louder, Self::Faster, Self::Sound, Self::Emotion];

    /// Its name, as stored and asked for.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Laughter => "laughter",
            Self::Loud => "loud",
            Self::Pause => "pause",
            Self::Louder => "louder",
            Self::Faster => "faster",
            Self::Sound => "sound",
            Self::Emotion => "emotion",
        }
    }

    /// The kind called `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// What to say of a kind whose model is experimental.
    #[must_use]
    pub const fn caveat(self) -> Option<&'static str> {
        match self {
            Self::Laughter => Some("Laughter detection is experimental: look before using one."),
            Self::Sound => Some("Named sounds are found by an experimental model: look before using one."),
            Self::Emotion => Some("Emotion is an experimental guess about a person."),
            Self::Loud | Self::Pause | Self::Louder | Self::Faster => None,
        }
    }
}

/// A part of a recording's analysis that is not there, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    /// The part, such as `events`.
    pub part: String,
    /// Why.
    pub reason: String,
}

/// What was found about a recording as a whole.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// Its integrated loudness, LUFS.
    pub loudness_lufs: Option<f64>,
    /// The noise outside speech, LUFS.
    pub background_db: Option<f64>,
    /// How far speech is above the noise, dB.
    pub speech_over_noise_db: Option<f64>,
    /// Seconds each speaker talks, by number.
    pub talk: Vec<(u32, f64)>,
    /// What is not there.
    pub skipped: Vec<Skipped>,
    /// The words of the transcript were known, so pauses and pace were read.
    pub words: bool,
    /// Emotion was asked for.
    pub emotion_asked: bool,
    /// The sounds looked for.
    pub phrases: Vec<String>,
}

/// One analysis of a recording.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysed {
    /// About the file as a whole.
    pub facts: Facts,
    /// Its moments.
    pub moments: Vec<SoundMoment>,
}

impl Analysed {
    /// As the store keeps it, for one media item and the file and engine it is of.
    #[must_use]
    pub fn kept(
        self,
        project: &str,
        media_id: &str,
        file_key: &str,
        engine_key: &str,
    ) -> (SoundAnalysis, Vec<SoundMoment>) {
        let analysis = SoundAnalysis {
            project: project.to_owned(),
            media_id: media_id.to_owned(),
            file_key: file_key.to_owned(),
            engine_key: engine_key.to_owned(),
            // Numbers and text only, which always make JSON.
            facts: serde_json::to_value(self.facts).unwrap_or_default(),
        };
        (analysis, self.moments)
    }
}

/// What a stored analysis says about its file.
#[must_use]
pub fn facts_of(stored: &SoundAnalysis) -> Facts {
    Facts::deserialize(&stored.facts).unwrap_or_default()
}

/// Whether `stored` still answers for a media item: the same file, the same engine when one is there to ask, and
/// emotion looked at when it is wanted.
#[must_use]
pub fn answers(stored: &SoundAnalysis, file_key: &str, engine_key: Option<&str>, emotion: bool) -> bool {
    stored.file_key == file_key
        && engine_key.is_none_or(|key| stored.engine_key == key)
        && (!emotion || facts_of(stored).emotion_asked)
}

/// What listening to a recording gave.
#[derive(Debug, Default)]
pub struct Listened {
    /// Who speaks when; `None` when the engine does not tell speakers apart.
    pub turns: Option<Vec<Turn>>,
    /// The analysis, when asked for and the engine takes files.
    pub analysed: Option<Analysed>,
}

/// One word of the transcript, in seconds of the media.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SpokenWord {
    /// The word.
    #[serde(default)]
    pub text: String,
    /// Start.
    pub start: f64,
    /// End.
    pub end: f64,
}

/// One sentence of the transcript, as Scarlet has it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Spoken {
    /// Start.
    pub start: f64,
    /// End.
    pub end: f64,
    /// Its words.
    #[serde(default)]
    pub words: Vec<SpokenWord>,
}

/// What an analysis is asked for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask<'a> {
    /// The transcript, for pauses and pace; empty when there is none yet.
    pub words: &'a [Spoken],
    /// Emotion too (the owner's switch).
    pub emotion: bool,
}

/// The parts the engine is asked for, and the reasons of those it does not offer.
struct Plan {
    asked: Vec<Ability>,
    skipped: Vec<Skipped>,
}

/// The slots of the analysis; loudness is a call of its own.
const SLOTS: [Ability; 4] = [Ability::Events, Ability::Noise, Ability::Delivery, Ability::Emotion];

impl Plan {
    fn new(engine: &Engine, emotion: bool) -> Self {
        let mut plan = Self { asked: Vec::new(), skipped: Vec::new() };
        let wanted = SLOTS.into_iter().chain([Ability::Loudness]).filter(|a| emotion || *a != Ability::Emotion);
        for ability in wanted {
            match engine.missing(ability) {
                None => plan.asked.push(ability),
                Some(reason) => plan.skipped.push(Skipped { part: ability.name().into(), reason }),
            }
        }
        plan
    }

    fn asks(&self, ability: Ability) -> bool {
        self.asked.contains(&ability)
    }

    /// The slots of the job, with the features they need.
    fn slots(&self) -> Option<(AnalysisOptions, Vec<String>)> {
        let slots = SLOTS.into_iter().filter(|ability| self.asks(*ability));
        let features: Vec<String> = slots.map(|ability| ability.feature().to_owned()).collect();
        let auto = |ability| if self.asks(ability) { "auto".to_owned() } else { String::new() };
        let options = AnalysisOptions {
            events: auto(Ability::Events),
            affect: auto(Ability::Emotion),
            delivery: self.asks(Ability::Delivery),
            noise: self.asks(Ability::Noise),
            ..AnalysisOptions::default()
        };
        (!features.is_empty()).then_some((options, features))
    }
}

/// The feature of an engine that takes our words with a job; one without it refuses the whole job.
pub(super) const TRANSCRIPT: &str = "jobs.external_transcript";

/// A job that recognises nothing: the words, if any, come from us, when the engine takes them.
fn job(engine: &Engine, source: super::proto::Source, words: &[Spoken]) -> SubmitRequest {
    let segments = words.iter().map(|spoken| Segment {
        start_s: spoken.start,
        end_s: spoken.end,
        words: spoken
            .words
            .iter()
            .map(|w| Word { word: w.text.clone(), start_s: w.start, end_s: w.end, probability: 1.0 })
            .collect(),
        ..Segment::default()
    });
    let segments: Vec<Segment> = if engine.lists(TRANSCRIPT) { segments.collect() } else { Vec::new() };
    let told = !segments.is_empty();
    SubmitRequest {
        job_id: uuid::Uuid::new_v4().to_string(),
        file_ref: uuid::Uuid::new_v4().to_string(),
        source: Some(source),
        asr: Some(AsrOptions { family: AsrFamily::External.into(), ..AsrOptions::default() }),
        external_transcript: told.then(|| ExternalTranscript { segments, ..ExternalTranscript::default() }),
        required_features: if told { vec![TRANSCRIPT.into()] } else { Vec::new() },
        priority: engine.priority(),
        ..SubmitRequest::default()
    }
}

impl Engine {
    /// Why this engine cannot analyse or find sounds at all; `None` when it can be asked.
    #[must_use]
    pub fn analyses(&self) -> Option<&'static str> {
        self.no_jobs()
    }

    /// Names what answers: the engine's version, its analysis models and what it offers. Another one analyses again.
    pub async fn sound_key(&self) -> String {
        let offered: Vec<&str> =
            Ability::ALL.into_iter().filter(|ability| self.missing(*ability).is_none()).map(Ability::name).collect();
        let models = self.analysis_models().await.unwrap_or_default().join(",");
        format!("{};{};{models}", self.version().unwrap_or_default(), offered.join(","))
    }

    /// The model sets installed for analysis.
    async fn analysis_models(&self) -> Result<Vec<String>, EngineError> {
        let mut admin = self.admin()?;
        let mut request = tonic::Request::new(ListModelSetsRequest {});
        request.set_timeout(super::client::REQUEST);
        let answer = admin.list_model_sets(request).await.map_err(|status| EngineError::from_status(&status))?;
        let sets = answer.into_inner().sets.into_iter();
        let mut names: Vec<String> = sets
            .filter(|set| !set.slot.is_empty() && set.state() == ModelSetState::Installed)
            .map(|set| set.name)
            .collect();
        names.sort();
        Ok(names)
    }

    /// The speakers of a whole recording, and with `ask` its analysis, from one job.
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn listen(
        &self,
        recording: Recording<'_>,
        ask: Option<Ask<'_>>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<Listened, EngineError> {
        let speakers = self.missing(Ability::Speakers).is_none();
        if !self.takes_files() {
            let turns = if speakers {
                Some(super::speakers::over_http(self, recording, progress, cancel).await?)
            } else {
                None
            };
            return Ok(Listened { turns, analysed: None });
        }
        let plan = ask.map(|ask| Plan::new(self, ask.emotion));
        let slots = plan.as_ref().and_then(Plan::slots);
        let loudness = plan.as_ref().is_some_and(|plan| plan.asks(Ability::Loudness));
        // An analysis hears what a copy cut down to speech has lost, and loudness is of the file's own channels.
        let as_recorded = slots.is_some() || loudness;
        if !speakers && !as_recorded {
            let analysed = plan.map(|plan| Analysed {
                facts: Facts { skipped: plan.skipped, ..Facts::default() },
                moments: Vec::new(),
            });
            return Ok(Listened { turns: None, analysed });
        }
        let shared = self.share()?.file(if as_recorded { 0 } else { SPEECH_HZ }).await?;
        cut(recording, shared.path(), as_recorded, cancel).await?;
        let words = ask.map_or(&[][..], |ask| if slots.is_some() { ask.words } else { &[] });
        let mut result = JobResult::default();
        if speakers || slots.is_some() {
            let mut request = job(self, shared.source.clone(), words);
            if speakers {
                request.diarization = Some(DiarizationOptions { enabled: true, ..DiarizationOptions::default() });
                request.required_features.push(Ability::Speakers.feature().into());
            }
            if let Some((options, features)) = slots {
                request.analysis = Some(options);
                request.required_features.extend(features);
            }
            result = self.run_job(request, progress, cancel).await?;
        }
        let records = std::mem::take(&mut result.diarize_records);
        let turns = speakers.then(|| numbered(records.into_iter().map(|r| (r.start_s, r.end_s, r.speaker))));
        let Some(plan) = plan else { return Ok(Listened { turns, analysed: None }) };
        let mut analysed = read(result.analysis.unwrap_or_default(), ask.unwrap_or_default(), &plan);
        analysed.facts.talk = talk(turns.as_deref().unwrap_or_default());
        if let Some(reason) = self.missing(Ability::Speakers) {
            analysed.facts.skipped.push(Skipped { part: Ability::Speakers.name().into(), reason });
        }
        if plan.asks(Ability::Loudness) {
            match self.loudness(shared.path(), cancel).await {
                Ok(loudness) => analysed.facts.loudness_lufs = loudness.integrated_lufs,
                Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
                Err(error) => {
                    let part = Ability::Loudness.name().into();
                    analysed.facts.skipped.push(Skipped { part, reason: error.to_string() });
                }
            }
        }
        Ok(Listened { turns, analysed: Some(analysed) })
    }

    /// Where the sounds described in `phrases` are (`sound_spans`), at most [`PHRASES`] of them.
    ///
    /// # Errors
    /// [`EngineError`]; [`EngineError::Missing`] without the model, before anything is sent.
    pub async fn find_sounds(
        &self,
        recording: Recording<'_>,
        phrases: &[String],
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<SoundMoment>, EngineError> {
        self.require(Ability::SoundSpans)?;
        let shared = self.share()?.file(0).await?;
        cut(recording, shared.path(), true, cancel).await?;
        let mut request = job(self, shared.source.clone(), &[]);
        request.analysis = Some(AnalysisOptions {
            sound_spans: "auto".into(),
            sound_prompts: phrases.iter().take(PHRASES).cloned().collect(),
            ..AnalysisOptions::default()
        });
        request.required_features.push(Ability::SoundSpans.feature().into());
        let analysis = self.run_job(request, progress, cancel).await?.analysis.unwrap_or_default();
        let part = Ability::SoundSpans.name();
        if let Some(report) = analysis.slots.iter().find(|report| {
            report.slot == part && matches!(report.state(), AnalysisSlotState::Skipped | AnalysisSlotState::Failed)
        }) {
            return Err(EngineError::Missing(format!("Sounds were not looked for: {}.", words_of(&report.reason))));
        }
        Ok(best(analysis.sound_spans.iter().filter_map(|e| event(Kind::Sound, e)).collect()))
    }
}

async fn cut(
    recording: Recording<'_>,
    out: &std::path::Path,
    as_recorded: bool,
    cancel: &CancellationToken,
) -> Result<(), EngineError> {
    let (ffmpeg, file, heard) = (recording.ffmpeg, recording.file, recording.heard);
    let cut = if as_recorded {
        extract::sound(ffmpeg, file, out, heard, cancel).await
    } else {
        extract::speech(ffmpeg, file, out, heard, cancel).await
    };
    cut.map_err(super::error::extract_error)
}

/// Why the engine left a part out, in words.
fn words_of(code: &str) -> String {
    let known = if code.is_empty() { Some("the engine gave no reason") } else { reason_words(code) };
    known.map_or_else(|| plain(code), str::to_owned)
}

fn times(start: f64, end: f64) -> bool {
    start.is_finite() && end.is_finite() && start >= 0.0 && end >= start
}

fn moment(kind: Kind, label: &str, start_s: f64, end_s: f64, score: f64) -> Option<SoundMoment> {
    let label = remote_text(label, LABEL_CHARS);
    let score = if score.is_finite() { score.clamp(0.0, 1.0) } else { 0.0 };
    let usable = times(start_s, end_s) && !label.is_empty();
    usable.then(|| SoundMoment { kind: kind.name().into(), label, start_s, end_s, score })
}

fn event(kind: Kind, e: &SoundEvent) -> Option<SoundMoment> {
    moment(kind, &e.label, e.start_s, e.end_s, e.score)
}

/// The best [`MOMENTS`] of them.
fn best(mut moments: Vec<SoundMoment>) -> Vec<SoundMoment> {
    moments.sort_by(|a, b| b.score.total_cmp(&a.score));
    moments.truncate(MOMENTS);
    moments
}

fn read(analysis: Analysis, ask: Ask<'_>, plan: &Plan) -> Analysed {
    let mut skipped = plan.skipped.clone();
    for report in &analysis.slots {
        if report.state() != AnalysisSlotState::Done {
            let how = if report.state() == AnalysisSlotState::Partial { "only in part: " } else { "" };
            let reason = format!("{how}{}", words_of(&report.reason));
            skipped.push(Skipped { part: remote_text(&report.slot, LABEL_CHARS), reason });
        }
    }
    let mut moments: Vec<SoundMoment> = Vec::new();
    for e in &analysis.events {
        let kind = if e.label.eq_ignore_ascii_case("laughter") { Kind::Laughter } else { Kind::Sound };
        moments.extend(event(kind, e));
    }
    for e in &analysis.loud_sounds {
        // How far above the noise it is, 30 LU being as loud as it gets.
        let score = e.over_background_db.map_or(e.score, |over| over / 30.0);
        moments.extend(moment(Kind::Loud, &e.label, e.start_s, e.end_s, score));
    }
    moments.extend(louder(&analysis.turns));
    moments.extend(faster(&analysis.turns, ask.words));
    if plan.asks(Ability::Emotion) {
        moments.extend(analysis.turns.iter().filter_map(emotion));
    }
    let words = !ask.words.is_empty();
    if words {
        moments.extend(pauses(ask.words));
    } else {
        let reason = "there is no transcript yet, so pauses and pace are not known".to_owned();
        skipped.push(Skipped { part: "pauses".into(), reason });
    }
    let noise = analysis.noise.unwrap_or_default();
    let finite = |value: Option<f64>| value.filter(|v| v.is_finite());
    let facts = Facts {
        background_db: finite(noise.background_db),
        speech_over_noise_db: finite(noise.speech_over_noise_db),
        skipped,
        words,
        emotion_asked: plan.asks(Ability::Emotion),
        ..Facts::default()
    };
    Analysed { facts, moments: best(moments) }
}

fn louder(turns: &[TurnVoice]) -> impl Iterator<Item = SoundMoment> {
    turns.iter().filter_map(|turn| {
        let delta = turn.delivery?.loudness_delta_db.filter(|delta| *delta >= LOUDER_LU)?;
        moment(Kind::Louder, "louder", turn.start_s, turn.end_s, delta / 12.0)
    })
}

/// Words per minute between two times, counted as the engine does: without the gaps over a second.
fn words_per_minute(words: &[&SpokenWord], start: f64, end: f64) -> Option<f64> {
    let inside = |w: &&&SpokenWord| (start..end).contains(&f64::midpoint(w.start, w.end));
    let (mut count, mut seconds, mut heard_to) = (0.0, 0.0, None);
    for word in words.iter().filter(inside) {
        let gap = heard_to.map_or(0.0, |to: f64| (word.start - to).max(0.0));
        seconds += word.end - word.start + if gap > 1.0 { 0.0 } else { gap };
        count += 1.0;
        heard_to = Some(word.end);
    }
    (seconds > 0.0).then(|| count * 60.0 / seconds)
}

/// The turns spoken faster than their speaker's usual pace; from our words where the engine was not given them.
fn faster(turns: &[TurnVoice], spoken: &[Spoken]) -> Vec<SoundMoment> {
    let words = in_order(spoken);
    let pace = |turn: &TurnVoice| {
        let long = turn.end_s - turn.start_s >= PACE_TURN_S;
        let told = turn.delivery?.words_per_minute;
        told.or_else(|| words_per_minute(&words, turn.start_s, turn.end_s))
            .filter(|wpm| long && wpm.is_finite() && *wpm > 0.0)
    };
    let mut speakers: HashMap<&str, Vec<f64>> = HashMap::new();
    for turn in turns {
        speakers.entry(turn.speaker.as_str()).or_default().extend(pace(turn));
    }
    let usual = |speaker: &str| {
        let mut all = speakers.get(speaker).filter(|all| all.len() >= PACE_TURNS)?.clone();
        all.sort_by(f64::total_cmp);
        all.get(all.len() / 2).copied()
    };
    let fast = |turn: &TurnVoice| {
        let ratio = pace(turn)? / usual(&turn.speaker)?;
        (ratio >= FASTER).then(|| moment(Kind::Faster, "faster", turn.start_s, turn.end_s, ratio - 1.0))?
    };
    turns.iter().filter_map(fast).collect()
}

fn emotion(turn: &TurnVoice) -> Option<SoundMoment> {
    let top = turn.affect.iter().filter(|a| a.score.is_finite()).max_by(|a, b| a.score.total_cmp(&b.score))?;
    let telling = top.score >= EMOTION_SCORE && !top.label.eq_ignore_ascii_case("neutral");
    telling.then(|| moment(Kind::Emotion, &top.label, turn.start_s, turn.end_s, top.score))?
}

/// The words with usable times, in the order they are said.
fn in_order(spoken: &[Spoken]) -> Vec<&SpokenWord> {
    let mut words: Vec<&SpokenWord> = spoken.iter().flat_map(|s| &s.words).filter(|w| times(w.start, w.end)).collect();
    words.sort_by(|a, b| a.start.total_cmp(&b.start));
    words
}

/// The gaps between words that are long, inside the speech.
fn pauses(spoken: &[Spoken]) -> Vec<SoundMoment> {
    let words = in_order(spoken);
    let mut heard_to = f64::INFINITY;
    let mut pauses = Vec::new();
    for word in words {
        if word.start - heard_to >= LONG_PAUSE_S {
            let score = (word.start - heard_to) / 10.0;
            pauses.extend(moment(Kind::Pause, "long pause", heard_to, word.start, score));
        }
        heard_to = if heard_to.is_finite() { heard_to.max(word.end) } else { word.end };
    }
    pauses
}

/// Seconds each speaker talks, in the order they are first heard.
fn talk(turns: &[Turn]) -> Vec<(u32, f64)> {
    let mut seconds = BTreeMap::new();
    for turn in turns {
        *seconds.entry(turn.speaker).or_insert(0.0) += turn.end - turn.start;
    }
    seconds.into_iter().collect()
}

/// One line about a file: its loudness, its noise and who speaks how long.
#[must_use]
pub fn summary(media_id: &str, facts: &Facts) -> String {
    let mut parts = Vec::new();
    if let Some(loudness) = facts.loudness_lufs {
        parts.push(format!("{loudness:.0} LUFS"));
    }
    if let Some(noise) = facts.background_db {
        parts.push(format!("noise {noise:.0}"));
    }
    if let Some(over) = facts.speech_over_noise_db {
        parts.push(format!("voice +{over:.0} dB"));
    }
    for (speaker, seconds) in facts.talk.iter().take(SPEAKERS_LISTED) {
        // Whole seconds of one recording.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a talk time is not negative")]
        let whole = seconds.round() as u64;
        parts.push(format!("S{speaker} {}:{:02}", whole / 60, whole % 60));
    }
    if facts.talk.len() > SPEAKERS_LISTED {
        parts.push(format!("+{} speakers", facts.talk.len() - SPEAKERS_LISTED));
    }
    let mut line = format!("{}:", remote_text(media_id, LABEL_CHARS));
    for (at, part) in parts.iter().enumerate() {
        if line.len() + part.len() + 2 > LINE_CHARS {
            break;
        }
        let comma = if at == 0 { "" } else { "," };
        // Writing to a String cannot fail.
        let _ = write!(line, "{comma} {part}");
    }
    if parts.is_empty() {
        line.push_str(" nothing measured");
    }
    line
}
