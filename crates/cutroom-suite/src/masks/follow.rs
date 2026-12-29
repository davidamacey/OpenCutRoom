//! From a file and prompts to a mask video: the frames of the file, the service's masks of them, and the matte.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;

use super::matte::{Pictures, verify};
use super::source::{self, SourceFrame};
use super::{
    FollowDirection, FollowRange, FollowRequest, FollowedSubject, MAX_RANGE_US, MaskAbilities, MaskError, MaskFrame,
    MaskFrames, MaskPoint, MaskProvider, MaskQuality, MaskSubject, TimedPrompt, keep,
};
use crate::voice::jobs::work_folder;
use crate::voice::provider::Progress;

/// How long a busy service is waited for in one job, and the longest one pause.
const BUSY_WAIT: Duration = Duration::from_secs(600);
const BUSY_PAUSE: u32 = 60;
/// How far a service's frame time may be from the file's: some readers count in milliseconds.
const SAME_FRAME_US: u64 = 500;
/// Two clicks this near, as parts of the picture, are on one spot.
const SAME_SPOT: f64 = 0.005;

/// One follow to turn into a mask video.
pub struct MatteJob<'a> {
    /// The mask service.
    pub provider: &'a dyn MaskProvider,
    /// What it said it can do.
    pub abilities: &'a MaskAbilities,
    /// The `ffmpeg` program; `ffprobe` is the one beside it.
    pub ffmpeg: &'a Path,
    /// Where the finished mask videos are kept.
    pub data_dir: &'a Path,
    /// The video to follow in.
    pub source: &'a Path,
    /// Names the video as it is on disk now.
    pub source_key: &'a str,
    /// The part of the file wanted, microseconds from its start.
    pub span_us: (u64, u64),
    /// Which way to follow.
    pub direction: FollowDirection,
    /// Quick or careful.
    pub quality: MaskQuality,
    /// The subjects with their prompts.
    pub subjects: &'a [FollowedSubject],
}

/// A finished mask video.
#[derive(Debug, Clone, PartialEq)]
pub struct Matte {
    /// The kept file.
    pub file: PathBuf,
    /// The time in the source of its first frame.
    pub start_us: u64,
    /// How many frames it has.
    pub frames: u64,
    data_dir: PathBuf,
    key: String,
}

impl Matte {
    /// The media item it was added to `project` as before.
    pub async fn media_in(&self, project: &str) -> Option<String> {
        keep::look(&self.data_dir, &self.key).await?.media.remove(project)
    }

    /// Keeps the media item it became in `project`.
    ///
    /// # Errors
    /// [`MaskError::Io`].
    pub async fn remember(&self, project: &str, media: &str) -> Result<(), MaskError> {
        let Some(mut kept) = keep::look(&self.data_dir, &self.key).await else { return Ok(()) };
        kept.media.insert(project.to_owned(), media.to_owned());
        keep::write(&self.data_dir, &self.key, &kept).await
    }
}

/// The frames to follow, and what the service is asked.
struct Plan {
    /// The range sent, which holds exactly these frames of the file.
    request: FollowRequest,
    /// The frames the service is to answer: the range's, from or up to a prompt when it follows one way.
    frames: Vec<SourceFrame>,
}

fn bad(why: impl Into<String>) -> MaskError {
    MaskError::BadRequest(why.into())
}

fn too_long(limit_us: u64) -> MaskError {
    let seconds = Duration::from_micros(limit_us).as_secs_f64();
    bad(format!("A subject is followed through at most {seconds} seconds at once. Pick a shorter part."))
}

const OUTSIDE: &str = "Mark the subject inside the range it is followed through.";

/// One prompt a frame, of prompts in time order. The page can mark one frame of the file twice, for in slow motion two
/// frames of the timeline show it: the clicks of both count, and of two clicks at one spot, and of two boxes or two
/// descriptions, the later one.
fn merged(prompts: Vec<TimedPrompt>) -> Vec<TimedPrompt> {
    let mut frames: Vec<TimedPrompt> = Vec::with_capacity(prompts.len());
    for later in prompts {
        let Some(frame) = frames.last_mut().filter(|frame| frame.time_us == later.time_us) else {
            frames.push(later);
            continue;
        };
        let near = |a: &MaskPoint, b: &MaskPoint| (a.x - b.x).abs() < SAME_SPOT && (a.y - b.y).abs() < SAME_SPOT;
        frame.prompt.points.retain(|had| !later.prompt.points.iter().any(|new| near(had, new)));
        frame.prompt.points.extend(later.prompt.points);
        frame.prompt.area = later.prompt.area.or(frame.prompt.area);
        frame.prompt.text = later.prompt.text.or_else(|| frame.prompt.text.take());
    }
    frames
}

/// Snaps the range and the prompts to the file's frames. `frames` holds the one shown at the start and, when the file
/// goes on, at least one after the end.
fn plan(job: &MatteJob<'_>, frames: &[SourceFrame], limit_us: u64) -> Result<Plan, MaskError> {
    let (from_us, to_us) = job.span_us;
    let first = source::shown(frames, from_us);
    let end = frames.partition_point(|f| f.time_us < to_us).max(first);
    let inside = frames.get(first..end).unwrap_or_default();
    let (Some(start), Some(last)) = (inside.first(), inside.last()) else { return Err(bad(OUTSIDE)) };
    if from_us > last.time_us + last.duration_us {
        return Err(bad(OUTSIDE));
    }
    // Half-way to the frames next to the range, so that a service's rounding cannot take one more or one fewer.
    let lead = first.checked_sub(1).map_or(0, |p| (start.time_us - frames[p].time_us) / 2);
    let start_us = start.time_us - lead;
    let end_us = (last.time_us + (last.duration_us / 2).max(1)).min(start_us + limit_us);
    let inside: Vec<SourceFrame> = inside.iter().copied().take_while(|f| f.time_us < end_us).collect();

    let mut subjects = job.subjects.to_vec();
    for subject in &mut subjects {
        for prompt in &mut subject.prompts {
            // A time means the frame shown then.
            let shown = frames[source::shown(frames, prompt.time_us)];
            let held = inside.iter().any(|f| f.time_us == shown.time_us);
            if !held || prompt.time_us >= last.time_us + last.duration_us {
                return Err(bad(OUTSIDE));
            }
            prompt.time_us = shown.time_us;
        }
        subject.prompts = merged(std::mem::take(&mut subject.prompts));
    }
    let range = FollowRange { start_us, end_us, direction: job.direction, quality: job.quality };
    let request = FollowRequest { range, subjects };
    request.check()?;
    let prompted = || request.subjects.iter().flat_map(|s| &s.prompts).map(|p| p.time_us);
    let (from, to) = match job.direction {
        FollowDirection::Both => (0, u64::MAX),
        FollowDirection::Forward => (prompted().min().unwrap_or(0), u64::MAX),
        FollowDirection::Back => (0, prompted().max().unwrap_or(u64::MAX)),
    };
    let frames = inside.into_iter().filter(|f| (from..=to).contains(&f.time_us)).collect();
    Ok(Plan { request, frames })
}

/// Asks to follow, waiting while the service is busy.
async fn ask(
    job: &MatteJob<'_>,
    request: &FollowRequest,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<MaskFrames, MaskError> {
    let mut waited = Duration::ZERO;
    loop {
        let asked = job.provider.follow(job.source, request.range, &request.subjects);
        let answer = tokio::select! {
            () = cancel.cancelled() => return Err(MaskError::Cancelled),
            answer = asked => answer,
        };
        let Err(MaskError::Busy { retry_after_s }) = answer else { return answer };
        let pause = Duration::from_secs(u64::from(retry_after_s.clamp(1, BUSY_PAUSE)));
        waited += pause;
        if waited > BUSY_WAIT {
            return Err(MaskError::Busy { retry_after_s });
        }
        progress(0.02, "Waiting for the mask service, which is busy");
        tokio::select! {
            () = cancel.cancelled() => return Err(MaskError::Cancelled),
            () = tokio::time::sleep(pause) => {}
        }
    }
}

/// Takes the service's frames, which have to be `frames`, into `pictures`.
#[expect(clippy::cast_precision_loss, reason = "a count of frames")]
async fn take(
    mut answered: MaskFrames,
    frames: &[SourceFrame],
    pictures: &mut Pictures,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<(), MaskError> {
    let mut taken = 0;
    loop {
        let next = tokio::select! {
            () = cancel.cancelled() => return Err(MaskError::Cancelled),
            next = answered.next() => next,
        };
        let Some(frame) = next.transpose()? else { break };
        let expected = frames.get(taken).ok_or_else(|| {
            MaskError::BadAnswer(format!("more frames than the range has, which is {}", frames.len()))
        })?;
        if frame.time_us.abs_diff(expected.time_us) > SAME_FRAME_US {
            return Err(MaskError::BadAnswer("its frames are not those of the video".into()));
        }
        pictures.add(frame.objects).await?;
        taken += 1;
        progress(0.05 + 0.8 * taken as f64 / frames.len() as f64, "Following the subject");
    }
    if taken == frames.len() {
        Ok(())
    } else {
        Err(MaskError::BadAnswer(format!("{taken} frames, where the range has {}", frames.len())))
    }
}

/// Follows the subjects and makes the mask video, or answers the one kept from the same asking.
///
/// # Errors
/// [`MaskError`], whose message is what the user reads. Nothing is left behind.
pub async fn make_matte(
    job: &MatteJob<'_>,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<Matte, MaskError> {
    let prompts = job.subjects.iter().flat_map(|s| s.prompts.iter().map(|p| &p.prompt));
    job.abilities.allows(job.subjects.len(), prompts, job.quality)?;
    let limit_us = job.abilities.max_range_us.min(MAX_RANGE_US);
    let (from_us, to_us) = job.span_us;
    if to_us.saturating_sub(from_us) > limit_us {
        return Err(too_long(limit_us));
    }
    progress(0.01, "Reading the video");
    let picture = source::picture(job.ffmpeg, job.source, cancel).await?;
    let frames = source::frames(job.ffmpeg, job.source, picture, job.span_us, cancel).await?;
    let Plan { request, frames } = plan(job, &frames, limit_us)?;
    let (Some(start), Some(count)) = (frames.first().map(|f| f.time_us), u64::try_from(frames.len()).ok()) else {
        return Err(bad(OUTSIDE));
    };
    let key = keep::key(job.source_key, &job.abilities.model, &request)?;
    let matte =
        |file| Matte { file, start_us: start, frames: count, data_dir: job.data_dir.to_owned(), key: key.clone() };
    if keep::look(job.data_dir, &key).await.is_some() {
        return Ok(matte(keep::video(job.data_dir, &key)));
    }
    let work = work_folder(job.data_dir).await?;
    let mut pictures = Pictures::new(work.path(), picture);
    let answered = ask(job, &request, progress, cancel).await?;
    take(answered, &frames, &mut pictures, progress, cancel).await?;
    progress(0.86, "Making the mask video");
    let out = work.path().join("mask.mov");
    pictures.encode(job.ffmpeg, &frames, &out, cancel).await?;
    verify(job.ffmpeg, &out, picture, &frames, cancel).await?;
    let record = keep::Record { start_us: start, frames: count, ..keep::Record::default() };
    let file = keep::put(job.data_dir, &key, &out, &record).await?;
    Ok(matte(file))
}

/// Finds the subjects in the frame of `file` shown at `time_us`, and answers them with that frame's own time.
///
/// # Errors
/// [`MaskError`].
pub async fn find_in_file(
    provider: &dyn MaskProvider,
    ffmpeg: &Path,
    file: &Path,
    time_us: u64,
    subjects: &[MaskSubject],
    cancel: &CancellationToken,
) -> Result<MaskFrame, MaskError> {
    let (picture, time_us, png) = source::still(ffmpeg, file, time_us, cancel).await?;
    let objects = provider.find(&png, subjects).await?;
    let size = (picture.width, picture.height);
    if objects.iter().filter_map(|o| o.seen.as_ref()).any(|s| (s.mask.width(), s.mask.height()) != size) {
        let why = format!("a mask that is not the size of the picture, {} by {}", size.0, size.1);
        return Err(MaskError::BadAnswer(why));
    }
    Ok(MaskFrame { time_us, objects })
}

#[cfg(test)]
mod tests;
