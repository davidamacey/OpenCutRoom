//! AI masks: a service finds a subject in one frame and follows it through a range of a video, with a mask for every
//! frame. This module holds the shapes of `docs/design/13_mask_contract.md` and [`MaskProvider`], what an adapter to
//! such a service implements. Coordinates are of the picture as displayed, times are whole microseconds from the
//! file's start.

mod clip;
mod error;
mod follow;
mod keep;
mod mask;
mod matte;
mod service;
mod source;

use std::path::Path;

use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub use clip::FollowedClip;
pub use error::MaskError;
pub use follow::{Matte, MatteJob, find_in_file, make_matte};
pub use mask::Mask;
pub use service::MaskService;

/// Most subjects one call follows.
pub const MAX_OBJECTS: usize = 4;
/// The longest range of one call, in microseconds.
pub const MAX_RANGE_US: u64 = 60_000_000;
/// Most clicks in one prompt.
pub const MAX_POINTS: usize = 64;
/// Most frames one subject is prompted on.
pub const MAX_PROMPTS: usize = 64;
/// The longest description, in characters.
pub const MAX_TEXT: usize = 200;
/// The latest time in a file that is taken, a day.
const MAX_TIME_US: u64 = 86_400_000_000;

/// A click on the picture: 0 to 1 from the left and from the top.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MaskPoint {
    /// From the left edge.
    #[schema(minimum = 0, maximum = 1)]
    pub x: f64,
    /// From the top edge.
    #[schema(minimum = 0, maximum = 1)]
    pub y: f64,
    /// Whether what is here belongs to the subject (`true`) or is to be left out.
    pub keep: bool,
}

/// A rectangle on the picture: its left, top, right and bottom edges, each 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MaskBox {
    /// Left edge.
    #[schema(minimum = 0, maximum = 1)]
    pub x1: f64,
    /// Top edge.
    #[schema(minimum = 0, maximum = 1)]
    pub y1: f64,
    /// Right edge.
    #[schema(minimum = 0, maximum = 1)]
    pub x2: f64,
    /// Bottom edge.
    #[schema(minimum = 0, maximum = 1)]
    pub y2: f64,
}

/// What says which subject is meant, on one frame: clicks, a box or words, at least one of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MaskPrompt {
    /// Clicks on it and beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schema(max_items = 64)]
    pub points: Vec<MaskPoint>,
    /// A box around it.
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub area: Option<MaskBox>,
    /// What it is, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(max_length = 200)]
    pub text: Option<String>,
}

/// A subject to find in one frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MaskSubject {
    /// Its number, chosen by the caller, from 1; the answer names it by this.
    #[schema(minimum = 1)]
    pub object: u32,
    /// What says which one it is.
    pub prompt: MaskPrompt,
}

/// A prompt and the frame it was made on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TimedPrompt {
    /// The time of that frame in the file.
    pub time_us: u64,
    /// What says which subject it is.
    pub prompt: MaskPrompt,
}

/// A subject to follow. A correction sends all its prompts again, the new one among them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FollowedSubject {
    /// Its number, chosen by the caller, from 1; every frame names it by this.
    #[schema(minimum = 1)]
    pub object: u32,
    /// Its prompts, one a frame, earliest first.
    #[schema(min_items = 1, max_items = 64)]
    pub prompts: Vec<TimedPrompt>,
}

/// Which way to follow a subject from the frames it was prompted on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FollowDirection {
    /// From its first prompt to the end of the range.
    Forward,
    /// From its last prompt back to the start of the range.
    Back,
    /// Through the whole range.
    #[default]
    Both,
}

/// Quick or careful.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaskQuality {
    /// For a look.
    Fast,
    /// For the film.
    #[default]
    Better,
}

/// The part of a file to follow in: every frame from `start_us` up to, not including, `end_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FollowRange {
    /// Where it starts.
    pub start_us: u64,
    /// Where it ends.
    pub end_us: u64,
    /// Which way to follow.
    pub direction: FollowDirection,
    /// Quick or careful.
    pub quality: MaskQuality,
}

/// What a service is asked to find in one picture, which is sent beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindRequest {
    /// The subjects to find.
    pub subjects: Vec<MaskSubject>,
}

/// What a service is asked to follow in a file, which is sent beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowRequest {
    /// Where in the file.
    pub range: FollowRange,
    /// The subjects to follow.
    pub subjects: Vec<FollowedSubject>,
}

/// A subject as seen in one frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SeenObject {
    /// How sure the model is, 0 to 1.
    #[schema(minimum = 0, maximum = 1)]
    pub score: f64,
    /// The box around its mask.
    #[serde(rename = "box")]
    pub area: MaskBox,
    /// The pixels it covers.
    pub mask: Mask,
}

/// One asked subject in one frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MaskedObject {
    /// Its number in the request.
    pub object: u32,
    /// Where it is; `null` when it is hidden, out of the picture or was not found.
    #[schema(required)]
    pub seen: Option<SeenObject>,
}

/// What a service answers for one picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FindAnswer {
    /// Every subject asked for, in the order of the request.
    pub objects: Vec<MaskedObject>,
}

/// The masks of one frame of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MaskFrame {
    /// The frame's own time in the file.
    pub time_us: u64,
    /// Every subject asked for, in the order of the request.
    pub objects: Vec<MaskedObject>,
}

/// One line of a service's answer to [`FollowRequest`]: the frames in media order, then `done`. An answer that stops
/// without `done` failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FollowEvent {
    /// The next frame.
    Frame(MaskFrame),
    /// The end.
    Done(FollowDone),
}

/// How following ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowDone {
    /// How many frames were answered.
    pub frames: u64,
    /// Why the range is not whole; `null` when it is.
    pub cut_short: Option<CutShort>,
}

/// Why following stopped before the end of the range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutShort {
    /// The time of the first frame that is missing.
    pub at_us: u64,
    /// One sentence for a person.
    pub reason: String,
}

/// The body of a service's error answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The error.
    pub error: RefusalDetail,
    /// With `busy` (429): when to ask again, in seconds; the `Retry-After` header says the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_s: Option<u32>,
}

/// One error of a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalDetail {
    /// `busy`, `bad_request`, `not_able` or `internal`.
    pub code: String,
    /// One sentence for a person.
    pub message: String,
}

/// A kind of prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PromptKind {
    /// Clicks.
    Points,
    /// A box.
    Box,
    /// Words.
    Text,
}

/// What a mask service can do now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MaskAbilities {
    /// The model it runs, as it names it.
    pub model: String,
    /// It finds a subject in one frame.
    pub find: bool,
    /// It follows a subject through a range.
    pub follow: bool,
    /// The prompts its model takes.
    pub prompts: Vec<PromptKind>,
    /// The qualities it offers.
    pub qualities: Vec<MaskQuality>,
    /// Most subjects a call takes.
    pub max_objects: u32,
    /// The longest range of a call, in microseconds.
    pub max_range_us: u64,
}

/// How a followed mask is used on its clip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaskUse {
    /// The subject alone is shown.
    #[default]
    Cutout,
    /// The clip's picture effects are limited to the subject.
    Effects,
}

/// The frames of one [`MaskProvider::follow`], in media order. It ends after the last frame of the range; an error is
/// its last item, so a result that is cut short cannot be taken for a whole one.
pub type MaskFrames = BoxStream<'static, Result<MaskFrame, MaskError>>;

/// A mask service. Dropping the future or the stream cancels the work.
pub trait MaskProvider: Send + Sync {
    /// What it can do now.
    fn abilities(&self) -> BoxFuture<'_, Result<MaskAbilities, MaskError>>;
    /// Finds subjects in one picture: `frame` is a JPEG or PNG as displayed. Answers every subject, in order.
    fn find<'a>(
        &'a self,
        frame: &'a [u8],
        subjects: &'a [MaskSubject],
    ) -> BoxFuture<'a, Result<Vec<MaskedObject>, MaskError>>;
    /// Follows subjects through a range of the file at `file`.
    fn follow<'a>(
        &'a self,
        file: &'a Path,
        range: FollowRange,
        subjects: &'a [FollowedSubject],
    ) -> BoxFuture<'a, Result<MaskFrames, MaskError>>;
}

impl MaskAbilities {
    /// Whether it can follow this many subjects with these prompts at this quality.
    ///
    /// # Errors
    /// [`MaskError::Unavailable`] that says what it cannot do.
    pub fn allows<'a>(
        &self,
        subjects: usize,
        prompts: impl Iterator<Item = &'a MaskPrompt>,
        quality: MaskQuality,
    ) -> Result<(), MaskError> {
        let cannot = |what: String| Err(MaskError::Unavailable(format!("This mask service {what}")));
        if !self.follow {
            return cannot("cannot follow a subject through a video.".into());
        }
        if subjects > self.max_objects as usize {
            return cannot(format!("follows at most {} subjects at once.", self.max_objects));
        }
        if !self.qualities.contains(&quality) {
            return cannot("does not offer that quality.".into());
        }
        for prompt in prompts {
            for (used, kind, name) in [
                (!prompt.points.is_empty(), PromptKind::Points, "clicks"),
                (prompt.area.is_some(), PromptKind::Box, "a box"),
                (prompt.text.is_some(), PromptKind::Text, "words"),
            ] {
                if used && !self.prompts.contains(&kind) {
                    return cannot(format!("cannot be told with {name}."));
                }
            }
        }
        Ok(())
    }
}

impl FollowRequest {
    /// Checks the range, the subjects and that every prompt is inside the range.
    ///
    /// # Errors
    /// [`MaskError::BadRequest`] that says what is wrong.
    pub fn check(&self) -> Result<(), MaskError> {
        check_range(self.range.start_us, self.range.end_us)?;
        check_followed(&self.subjects)?;
        let inside = |p: &TimedPrompt| (self.range.start_us..self.range.end_us).contains(&p.time_us);
        if self.subjects.iter().flat_map(|s| &s.prompts).all(inside) {
            Ok(())
        } else {
            Err(bad("Mark the subject inside the range it is followed through."))
        }
    }
}

fn bad(why: impl Into<String>) -> MaskError {
    MaskError::BadRequest(why.into())
}

impl MaskPrompt {
    /// Whether it names something, within the bounds.
    ///
    /// # Errors
    /// [`MaskError::BadRequest`] that says what is wrong.
    pub fn check(&self) -> Result<(), MaskError> {
        let on_picture = |values: &[f64]| values.iter().all(|v| (0.0..=1.0).contains(v));
        if self.points.is_empty() && self.area.is_none() && self.text.is_none() {
            return Err(bad("Click on the subject, draw a box around it or say what it is."));
        }
        if self.points.len() > MAX_POINTS {
            return Err(bad(format!("At most {MAX_POINTS} clicks on one frame.")));
        }
        if !self.points.iter().all(|p| on_picture(&[p.x, p.y])) {
            return Err(bad("A click is outside the picture."));
        }
        if self.area.is_some_and(|b| !on_picture(&[b.x1, b.y1, b.x2, b.y2]) || b.x1 >= b.x2 || b.y1 >= b.y2) {
            return Err(bad("The box is empty or outside the picture."));
        }
        if self.text.as_ref().is_some_and(|t| t.trim().is_empty() || t.chars().count() > MAX_TEXT) {
            return Err(bad(format!("Say what the subject is in 1 to {MAX_TEXT} characters.")));
        }
        Ok(())
    }
}

/// One to [`MAX_OBJECTS`] numbers, from 1, each once.
fn check_numbers(numbers: &[u32]) -> Result<(), MaskError> {
    if numbers.is_empty() || numbers.len() > MAX_OBJECTS {
        return Err(bad(format!("Pick 1 to {MAX_OBJECTS} subjects.")));
    }
    if numbers.iter().enumerate().any(|(i, n)| *n == 0 || numbers[..i].contains(n)) {
        return Err(bad("Number the subjects from 1, each once."));
    }
    Ok(())
}

/// Checks the subjects of a find.
///
/// # Errors
/// [`MaskError::BadRequest`] that says what is wrong.
pub fn check_subjects(subjects: &[MaskSubject]) -> Result<(), MaskError> {
    check_numbers(&subjects.iter().map(|s| s.object).collect::<Vec<_>>())?;
    subjects.iter().try_for_each(|s| s.prompt.check())
}

/// Checks the subjects of a follow as a service takes them: one prompt a frame, the earliest first.
///
/// # Errors
/// [`MaskError::BadRequest`] that says what is wrong.
pub fn check_followed(subjects: &[FollowedSubject]) -> Result<(), MaskError> {
    check_marks(subjects)?;
    if subjects.iter().all(|s| s.prompts.is_sorted_by(|a, b| a.time_us < b.time_us)) {
        Ok(())
    } else {
        Err(bad("Give one prompt a frame, the earliest first."))
    }
}

/// Checks the subjects of a follow as the page sends them: like [`check_followed`], but two marks may be of one time,
/// for they are merged by the file's frames before a service sees them.
///
/// # Errors
/// [`MaskError::BadRequest`] that says what is wrong.
pub fn check_marks(subjects: &[FollowedSubject]) -> Result<(), MaskError> {
    check_numbers(&subjects.iter().map(|s| s.object).collect::<Vec<_>>())?;
    for subject in subjects {
        if subject.prompts.is_empty() || subject.prompts.len() > MAX_PROMPTS {
            return Err(bad(format!("Mark each subject on 1 to {MAX_PROMPTS} frames.")));
        }
        if !subject.prompts.is_sorted_by_key(|p| p.time_us) {
            return Err(bad("Give one prompt a frame, the earliest first."));
        }
        subject.prompts.iter().try_for_each(|p| p.prompt.check())?;
    }
    Ok(())
}

/// Checks a range: not empty, and not longer than one call follows.
///
/// # Errors
/// [`MaskError::BadRequest`] that says what is wrong.
pub fn check_range(start_us: u64, end_us: u64) -> Result<(), MaskError> {
    if start_us >= end_us || end_us > MAX_TIME_US {
        return Err(bad("The range is empty or outside the file."));
    }
    if end_us - start_us > MAX_RANGE_US {
        return Err(bad(format!(
            "A subject is followed through at most {} seconds at once.",
            MAX_RANGE_US / 1_000_000
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
