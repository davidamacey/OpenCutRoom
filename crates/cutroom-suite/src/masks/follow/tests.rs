//! The job's middle, with real `ffmpeg` and a made-up mask service: the mask video keeps the source's frame times, a
//! range that is not whole is refused, and the same asking is answered from what is kept.

use std::process::Command as Program;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use futures_util::future::BoxFuture;

use super::*;
use crate::masks::{
    FollowRange, Mask, MaskBox, MaskFrames, MaskPoint, MaskPrompt, MaskedObject, PromptKind, SeenObject, TimedPrompt,
};

fn run(program: &str, args: &[&str], file: &Path) -> Vec<u8> {
    let out = Program::new(program).args(args).arg(file).output().expect("these tests need ffmpeg on PATH");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// The frames' times as `ffprobe` decodes them, from the file's start.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time in a short file")]
fn times(file: &Path) -> Vec<u64> {
    let ask = |entries: &str| {
        let args = ["-v", "error", "-select_streams", "v:0", "-show_entries", entries, "-of", "csv=p=0"];
        String::from_utf8(run("ffprobe", &args, file)).unwrap()
    };
    let start: f64 = ask("format=start_time").trim().parse().unwrap();
    let seconds = ask("frame=best_effort_timestamp_time");
    let mut times: Vec<u64> = seconds
        .lines()
        .filter_map(|line| line.split(',').next().unwrap().parse::<f64>().ok())
        .map(|t| ((t - start) * 1e6).round() as u64)
        .collect();
    times.sort_unstable();
    times
}

/// Twelve pictures of 64 by 48 with B-frames at an uneven rate: after the fifth the next comes 0.2 s late. Its first
/// time stamp is not 0.
fn uneven(dir: &Path) -> PathBuf {
    let file = dir.join("uneven.ts");
    let filter = "setpts='(N/30+gte(N\\,5)*0.2)/TB'";
    let args = [
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=64x48:r=30:d=0.4",
        "-vf",
        filter,
        "-fps_mode",
        "vfr",
        "-c:v",
        "libx264",
        "-bf",
        "2",
        "-pix_fmt",
        "yuv420p",
    ];
    run("ffmpeg", &args, &file);
    file
}

const SIDE: u32 = 8;

/// A square of 8 pixels that starts `left` pixels from the left edge and 4 from the top.
fn square(width: u32, height: u32, left: u32) -> Mask {
    let mut counts = vec![left * height + 4];
    for _ in 1..SIDE {
        counts.extend([SIDE, height - SIDE]);
    }
    counts.push(SIDE);
    counts.push(width * height - counts.iter().sum::<u32>());
    Mask::new(height, width, counts).unwrap()
}

#[derive(Clone, Copy, PartialEq)]
enum Manner {
    Whole,
    CutShort,
    OneShort,
    OneMore,
    OffBeat,
    BusyFirst,
    Silent,
}

/// A service that knows the file's frames and answers a square that moves a pixel a frame.
struct Fake {
    times: Vec<u64>,
    size: (u32, u32),
    manner: Manner,
    calls: AtomicUsize,
    asked: Mutex<Vec<(FollowRange, Vec<FollowedSubject>)>>,
    /// The size of the picture it was last shown.
    shown: Mutex<Option<(u32, u32)>>,
}

impl Fake {
    fn new(file: &Path, size: (u32, u32), manner: Manner) -> Self {
        Self {
            times: times(file),
            size,
            manner,
            calls: AtomicUsize::new(0),
            asked: Mutex::default(),
            shown: Mutex::default(),
        }
    }

    fn seen(&self, frame: usize, subjects: &[u32]) -> Vec<MaskedObject> {
        let (width, height) = self.size;
        let at = |left: u32| SeenObject {
            score: 0.9,
            area: MaskBox { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 },
            mask: square(width, height, left),
        };
        let left = u32::try_from(frame).unwrap();
        // A second subject sits further right, so that one matte covers both.
        subjects
            .iter()
            .enumerate()
            .map(|(i, object)| MaskedObject { object: *object, seen: Some(at(left + 20 * u32::try_from(i).unwrap())) })
            .collect()
    }
}

impl MaskProvider for Fake {
    fn abilities(&self) -> BoxFuture<'_, Result<MaskAbilities, MaskError>> {
        Box::pin(async { Ok(abilities()) })
    }

    fn find<'a>(
        &'a self,
        frame: &'a [u8],
        subjects: &'a [MaskSubject],
    ) -> BoxFuture<'a, Result<Vec<MaskedObject>, MaskError>> {
        let numbers: Vec<u32> = subjects.iter().map(|s| s.object).collect();
        // The picture's size is in a PNG's header.
        let size = |at: usize| u32::from_be_bytes(frame[at..at + 4].try_into().unwrap());
        *self.shown.lock().unwrap() = Some((size(16), size(20)));
        Box::pin(async move { Ok(self.seen(0, &numbers)) })
    }

    fn follow<'a>(
        &'a self,
        _file: &'a Path,
        range: FollowRange,
        subjects: &'a [FollowedSubject],
    ) -> BoxFuture<'a, Result<MaskFrames, MaskError>> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        self.asked.lock().unwrap().push((range, subjects.to_vec()));
        let numbers: Vec<u32> = subjects.iter().map(|s| s.object).collect();
        let prompts = || subjects.iter().flat_map(|s| &s.prompts).map(|p| p.time_us);
        let (from, to) = match range.direction {
            FollowDirection::Both => (range.start_us, range.end_us),
            FollowDirection::Forward => (prompts().min().unwrap(), range.end_us),
            FollowDirection::Back => (range.start_us, prompts().max().unwrap() + 1),
        };
        let mut frames: Vec<Result<MaskFrame, MaskError>> = self
            .times
            .iter()
            .enumerate()
            .filter(|(_, t)| (from..to).contains(t))
            .map(|(i, t)| Ok(MaskFrame { time_us: *t, objects: self.seen(i, &numbers) }))
            .collect();
        match self.manner {
            Manner::CutShort => {
                frames.truncate(3);
                frames.push(Err(MaskError::CutShort { at_us: self.times[3], reason: "Out of memory.".into() }));
            }
            Manner::OneShort => drop(frames.pop()),
            Manner::OneMore => frames.push(Ok(MaskFrame { time_us: range.end_us, objects: self.seen(0, &numbers) })),
            Manner::OffBeat => frames[2].as_mut().unwrap().time_us += 5_000,
            _ => {}
        }
        let manner = self.manner;
        Box::pin(async move {
            if manner == Manner::BusyFirst && call == 0 {
                return Err(MaskError::Busy { retry_after_s: 1 });
            }
            let answered = futures_util::stream::iter(frames);
            if manner == Manner::Silent {
                return Ok(answered.take(2).chain(futures_util::stream::pending()).boxed());
            }
            Ok(answered.boxed())
        })
    }
}

fn abilities() -> MaskAbilities {
    MaskAbilities {
        model: "made-up".into(),
        find: true,
        follow: true,
        prompts: vec![PromptKind::Points],
        qualities: vec![MaskQuality::Better],
        max_objects: 2,
        max_range_us: 60_000_000,
    }
}

fn click() -> MaskPrompt {
    MaskPrompt { points: vec![MaskPoint { x: 0.5, y: 0.5, keep: true }], ..MaskPrompt::default() }
}

fn one(time_us: u64) -> Vec<FollowedSubject> {
    vec![FollowedSubject { object: 1, prompts: vec![TimedPrompt { time_us, prompt: click() }] }]
}

struct Room {
    dir: tempfile::TempDir,
    file: PathBuf,
}

impl Room {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let file = uneven(dir.path());
        Self { dir, file }
    }

    fn job<'a>(
        &'a self,
        fake: &'a Fake,
        abilities: &'a MaskAbilities,
        subjects: &'a [FollowedSubject],
    ) -> MatteJob<'a> {
        MatteJob {
            provider: fake,
            abilities,
            ffmpeg: Path::new("ffmpeg"),
            data_dir: self.dir.path(),
            source: &self.file,
            source_key: "as it is",
            span_us: (0, 1_000_000),
            direction: FollowDirection::Both,
            quality: MaskQuality::Better,
            subjects,
        }
    }

    /// The files left of the job's work, and of what is kept.
    fn left(&self) -> (usize, usize) {
        let count = |folder: &str| std::fs::read_dir(self.dir.path().join(folder)).map_or(0, Iterator::count);
        (count("voice/work"), count("masks"))
    }
}

/// The white pixels' left edge and number in each picture of a mask video.
fn squares(file: &Path, width: usize, height: usize) -> Vec<(usize, usize)> {
    let out = Program::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"])
        .output()
        .unwrap();
    assert!(out.stdout.iter().all(|p| *p == 0 || *p == 255), "the matte is black and white, without loss");
    out.stdout
        .chunks_exact(width * height)
        .map(|picture| {
            let white = |x: usize| (0..height).any(|y| picture[y * width + x] == 255);
            ((0..width).find(|x| white(*x)).unwrap(), picture.iter().map(|p| usize::from(*p == 255)).sum())
        })
        .collect()
}

#[tokio::test]
async fn the_matte_keeps_the_uneven_frame_times_of_the_source() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::Whole);
    let source = &fake.times;
    assert_eq!(source.len(), 12);
    assert!(source[5] - source[4] > 200_000 && source[0] == 0, "{source:?}");

    let abilities = abilities();
    let subjects = one(source[4] + 100_000);
    let matte =
        make_matte(&room.job(&fake, &abilities, &subjects), &|_, _| {}, &CancellationToken::new()).await.unwrap();

    assert_eq!((matte.start_us, matte.frames), (0, 12));
    assert_eq!(times(&matte.file), *source, "the same frame times, to the microsecond");
    let seen = squares(&matte.file, 64, 48);
    assert_eq!(seen, (0..12).map(|i| (i, 64)).collect::<Vec<_>>(), "each picture has the mask of its frame");
    let probe = [
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=codec_name,pix_fmt,width,height:format=duration",
        "-of",
        "csv=p=0",
    ];
    let probe = String::from_utf8(run("ffprobe", &probe, &matte.file)).unwrap();
    assert!(probe.starts_with("ffv1,64,48,gray"), "{probe}");
    // The last frame lasts as long as the source's.
    let length: f64 = probe.lines().nth(1).unwrap().parse().unwrap();
    assert!((length - (Duration::from_micros(source[11]).as_secs_f64() + 1.0 / 30.0)).abs() < 1e-3, "{length}");
    let (range, sent) = fake.asked.lock().unwrap()[0].clone();
    assert!(range.start_us == 0 && range.end_us > source[11] && range.end_us < source[11] + 33_000, "{range:?}");
    assert_eq!(sent[0].prompts[0].time_us, source[4], "a time means the frame shown then");
    assert_eq!(room.left(), (0, 2));
}

#[tokio::test]
async fn a_part_of_the_file_starts_at_the_frame_shown_then_and_two_subjects_make_one_matte() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::Whole);
    let times = fake.times.clone();
    let abilities = abilities();
    let mut subjects = one(times[3]);
    subjects.push(FollowedSubject { object: 2, ..subjects[0].clone() });
    let mut job = room.job(&fake, &abilities, &subjects);
    // From the middle of the third frame to the middle of the seventh.
    job.span_us = (times[2] + 10_000, times[6] + 10_000);
    let matte = make_matte(&job, &|_, _| {}, &CancellationToken::new()).await.unwrap();
    assert_eq!((matte.start_us, matte.frames), (times[2], 5));
    assert_eq!(squares(&matte.file, 64, 48), (2..7).map(|i| (i, 128)).collect::<Vec<_>>());

    // Forward goes from the first prompt, back up to the last.
    job.direction = FollowDirection::Forward;
    let forward = make_matte(&job, &|_, _| {}, &CancellationToken::new()).await.unwrap();
    assert_eq!((forward.start_us, forward.frames), (times[3], 4));
    job.direction = FollowDirection::Back;
    let back = make_matte(&job, &|_, _| {}, &CancellationToken::new()).await.unwrap();
    assert_eq!((back.start_us, back.frames), (times[2], 2));
}

fn at(x: f64, keep: bool) -> MaskPoint {
    MaskPoint { x, y: 0.5, keep }
}

fn marked(time_us: u64, points: &[MaskPoint]) -> TimedPrompt {
    TimedPrompt { time_us, prompt: MaskPrompt { points: points.to_vec(), ..MaskPrompt::default() } }
}

/// In slow motion two frames of the timeline show one frame of the file, so the page can mark it twice.
#[tokio::test]
async fn two_marks_on_one_frame_of_the_file_become_one() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::Whole);
    let times = fake.times.clone();
    let abilities = abilities();
    let prompts = vec![
        marked(times[2] + 1_000, &[at(0.2, true), at(0.4, true)]),
        // The same time again, and later within the same frame: the click near 0.4 is now to be left out.
        marked(times[2] + 1_000, &[at(0.6, true)]),
        marked(times[2] + 20_000, &[at(0.401, false), at(0.2, true)]),
        marked(times[3] + 1_000, &[at(0.8, true)]),
    ];
    let subjects = vec![FollowedSubject { object: 1, prompts }];
    make_matte(&room.job(&fake, &abilities, &subjects), &|_, _| {}, &CancellationToken::new()).await.unwrap();
    let sent = fake.asked.lock().unwrap()[0].1[0].prompts.clone();
    let first = [at(0.6, true), at(0.401, false), at(0.2, true)];
    assert_eq!(sent, [marked(times[2], &first), marked(times[3], &[at(0.8, true)])]);
}

#[tokio::test]
async fn asking_again_costs_nothing_and_another_asking_is_followed_anew() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::BusyFirst);
    let abilities = abilities();
    let subjects = one(0);
    let cancel = CancellationToken::new();
    let steps = Mutex::new(Vec::new());
    let report = |_: f64, step: &str| steps.lock().unwrap().push(step.to_owned());
    // A busy service is waited for.
    let first = make_matte(&room.job(&fake, &abilities, &subjects), &report, &cancel).await.unwrap();
    assert!(steps.lock().unwrap().iter().any(|s| s.contains("busy")));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 2);

    let again = make_matte(&room.job(&fake, &abilities, &subjects), &|_, _| {}, &cancel).await.unwrap();
    assert_eq!((again, fake.calls.load(Ordering::SeqCst)), (first.clone(), 2));

    let mut changed = room.job(&fake, &abilities, &subjects);
    changed.source_key = "changed since";
    assert_ne!(make_matte(&changed, &|_, _| {}, &cancel).await.unwrap().file, first.file);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_range_that_is_not_whole_is_refused_and_nothing_is_kept() {
    let room = Room::new();
    for (manner, size, say) in [
        (Manner::CutShort, (64, 48), "followed only up to"),
        (Manner::OneShort, (64, 48), "11 frames, where the range has 12"),
        (Manner::OneMore, (64, 48), "more frames than the range has"),
        (Manner::OffBeat, (64, 48), "not those of the video"),
        (Manner::Whole, (48, 64), "not the size of the picture"),
    ] {
        let fake = Fake::new(&room.file, size, manner);
        let abilities = abilities();
        let subjects = one(0);
        let refused = make_matte(&room.job(&fake, &abilities, &subjects), &|_, _| {}, &CancellationToken::new()).await;
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains(say), "{refused}");
        assert_eq!(room.left(), (0, 0), "{say}");
    }
}

#[tokio::test]
async fn what_cannot_be_followed_is_refused_before_the_service_is_asked() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::Whole);
    let cancel = CancellationToken::new();
    let mut narrow = abilities();
    narrow.max_range_us = 100_000;
    let abilities = abilities();
    let start = one(0);
    let late = one(900_000);
    let mut words = one(0);
    words[0].prompts[0].prompt = MaskPrompt { text: Some("the dog".into()), ..MaskPrompt::default() };
    for (abilities, subjects, span, say) in [
        (&abilities, &start, (0, 61_000_000), "at most 60 seconds"),
        (&narrow, &start, (0, 200_000), "at most 0.1 seconds"),
        (&abilities, &start, (5_000_000, 6_000_000), "inside the range"),
        (&abilities, &late, (0, 200_000), "inside the range"),
        (&abilities, &words, (0, 1_000_000), "words"),
    ] {
        let mut job = room.job(&fake, abilities, subjects);
        job.span_us = span;
        let refused = make_matte(&job, &|_, _| {}, &cancel).await.unwrap_err().to_string();
        assert!(refused.contains(say), "{say}: {refused}");
    }
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cancel_stops_a_follow_within_a_second_and_leaves_no_file() {
    let room = Room::new();
    let fake = Fake::new(&room.file, (64, 48), Manner::Silent);
    let abilities = abilities();
    let subjects = one(0);
    let cancel = CancellationToken::new();
    let job = room.job(&fake, &abilities, &subjects);
    let stop = async {
        while fake.calls.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
        Instant::now()
    };
    let both = async { tokio::join!(make_matte(&job, &|_, _| {}, &cancel), stop) };
    let (ended, stopped) = tokio::time::timeout(Duration::from_secs(20), both).await.expect("it did not stop");
    assert!(matches!(ended, Err(MaskError::Cancelled)), "{ended:?}");
    assert!(stopped.elapsed() < Duration::from_secs(1));
    assert_eq!(room.left(), (0, 0));
}

#[tokio::test]
async fn a_find_shows_the_service_the_frame_of_that_time_as_displayed() {
    let room = Room::new();
    // Turned a quarter, as a phone writes it.
    let (plain, turned) = (room.dir.path().join("plain.mp4"), room.dir.path().join("turned.mp4"));
    run("ffmpeg", &["-v", "error", "-f", "lavfi", "-i", "testsrc=s=64x48:r=30:d=0.2", "-pix_fmt", "yuv420p"], &plain);
    let plain = plain.to_string_lossy().into_owned();
    run("ffmpeg", &["-v", "error", "-display_rotation", "90", "-i", &plain, "-c", "copy"], &turned);
    let fake = Fake { size: (48, 64), ..Fake::new(&turned, (48, 64), Manner::Whole) };
    let subjects = [MaskSubject { object: 1, prompt: click() }];
    let found =
        find_in_file(&fake, Path::new("ffmpeg"), &turned, 50_000, &subjects, &CancellationToken::new()).await.unwrap();
    assert_eq!(found.time_us, 33_333);
    assert_eq!(*fake.shown.lock().unwrap(), Some((48, 64)), "the picture is the one displayed");
    assert_eq!(found.objects[0].seen.as_ref().map(|s| (s.mask.width(), s.mask.height())), Some((48, 64)));

    let wrong = Fake { size: (48, 64), ..Fake::new(&room.file, (48, 64), Manner::Whole) };
    let found = find_in_file(&wrong, Path::new("ffmpeg"), &room.file, 0, &subjects, &CancellationToken::new()).await;
    assert!(
        found.is_err_and(|e| e.to_string().contains("not the size of the picture")),
        "a mask of another size is refused"
    );
}
