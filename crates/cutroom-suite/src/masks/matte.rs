//! The mask video: grey, white inside, lossless (FFV1), at the displayed picture's size, with each picture at its
//! frame's own time. The pictures are PNG files that `ffmpeg`'s concat demuxer reads with a length each
//! (<https://ffmpeg.org/ffmpeg-formats.html#concat-1>): a raw pipe would give them one rate.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use tokio_util::sync::CancellationToken;

use super::source::{self, Picture, SourceFrame};
use super::{Mask, MaskError, MaskedObject};

/// Times are written in microseconds throughout.
const CLOCK: &str = "1000000";

/// Paints the pixels of `mask` into `pixels`, rows from the top: the union of what is painted.
fn paint(pixels: &mut [u8], mask: &Mask) {
    let (width, height) = (mask.width() as usize, mask.height() as usize);
    let mut at = 0;
    for (i, run) in mask.counts().iter().enumerate() {
        let end = at + *run as usize;
        // Every other run is inside; the runs go down the columns.
        if i % 2 == 1 {
            for pixel in at..end {
                pixels[(pixel % height) * width + pixel / height] = u8::MAX;
            }
        }
        at = end;
    }
}

fn write_png(path: &Path, picture: Picture, objects: &[MaskedObject]) -> Result<(), MaskError> {
    let mut pixels = vec![0_u8; picture.width as usize * picture.height as usize];
    for seen in objects.iter().filter_map(|o| o.seen.as_ref()) {
        paint(&mut pixels, &seen.mask);
    }
    let failed = |e: png::EncodingError| MaskError::Io(std::io::Error::other(e));
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), picture.width, picture.height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&pixels).map_err(failed)?;
    writer.finish().map_err(failed)
}

/// The pictures of a mask video as they come, in a folder of their own.
pub(super) struct Pictures {
    folder: PathBuf,
    picture: Picture,
    written: usize,
}

fn name(number: usize) -> String {
    format!("{number:06}.png")
}

impl Pictures {
    pub(super) fn new(folder: &Path, picture: Picture) -> Self {
        Self { folder: folder.to_owned(), picture, written: 0 }
    }

    /// Adds the next frame's picture: every object seen in it.
    pub(super) async fn add(&mut self, objects: Vec<MaskedObject>) -> Result<(), MaskError> {
        let size = (self.picture.width, self.picture.height);
        if objects.iter().filter_map(|o| o.seen.as_ref()).any(|s| (s.mask.width(), s.mask.height()) != size) {
            let why = format!("a mask that is not the size of the picture, {} by {}", size.0, size.1);
            return Err(MaskError::BadAnswer(why));
        }
        let (path, picture) = (self.folder.join(name(self.written)), self.picture);
        tokio::task::spawn_blocking(move || write_png(&path, picture, &objects))
            .await
            .map_err(std::io::Error::other)??;
        self.written += 1;
        Ok(())
    }

    /// Writes the pictures to `out` as a video, each at the time of its frame in `frames`, the first at 0.
    pub(super) async fn encode(
        &self,
        ffmpeg: &Path,
        frames: &[SourceFrame],
        out: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), MaskError> {
        let list = self.folder.join("pictures.ffconcat");
        tokio::fs::write(&list, concat_list(frames)).await?;
        let held = frames.last().map_or(0, |f| f.duration_us);
        // The concat demuxer gives the last picture no length of its own.
        let lengths = format!("setts=duration=if(eq(N\\,{})\\,{held}\\,DURATION)", frames.len().saturating_sub(1));
        let mut args: Vec<OsString> =
            ["-nostdin", "-v", "error", "-y", "-f", "concat", "-safe", "0"].map(OsString::from).to_vec();
        args.extend(source::reading(&list));
        let video = ["-map", "0:v:0", "-c:v", "ffv1", "-level", "3", "-g", "1", "-pix_fmt", "gray"];
        args.extend(video.map(OsString::from));
        let clock = format!("1:{CLOCK}");
        let timing = ["-fps_mode", "passthrough", "-enc_time_base", &clock, "-bsf:v", &lengths];
        args.extend(timing.map(OsString::from));
        args.extend(["-video_track_timescale", CLOCK, "-f", "mov"].map(OsString::from));
        args.push(out.into());
        source::run(ffmpeg, &args, &list, cancel).await.map(drop)
    }
}

/// The list the concat demuxer reads: each picture and how long it is shown.
fn concat_list(frames: &[SourceFrame]) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for (number, frame) in frames.iter().enumerate() {
        let (seconds, micros) = (frame.duration_us / 1_000_000, frame.duration_us % 1_000_000);
        // Without the option the pictures' times are kept in 25ths of a second. Writing to a String cannot fail.
        let _ = write!(list, "file {}\noption framerate {CLOCK}\nduration {seconds}.{micros:06}\n", name(number));
    }
    list
}

/// Reads the finished video back: the picture's size, and a frame for each of `frames` at its time.
pub(super) async fn verify(
    ffmpeg: &Path,
    video: &Path,
    picture: Picture,
    frames: &[SourceFrame],
    cancel: &CancellationToken,
) -> Result<(), MaskError> {
    let wrong = |what: &str| Err(MaskError::Video(format!("The mask video came out with {what}.")));
    let made = source::picture(ffmpeg, video, cancel).await?;
    if (made.width, made.height) != (picture.width, picture.height) {
        return wrong("another size");
    }
    let (Some(first), Some(last)) = (frames.first(), frames.last()) else { return wrong("no frames") };
    let length = last.time_us + last.duration_us - first.time_us;
    let times = source::frames(ffmpeg, video, made, (0, length), cancel).await?;
    if times.len() != frames.len() {
        return wrong("another number of frames");
    }
    let off = |(a, b): (&SourceFrame, &SourceFrame)| a.time_us.abs_diff(b.time_us - first.time_us) > 2;
    if times.iter().zip(frames).any(off) {
        return wrong("other frame times");
    }
    let end = times.last().map_or(0, |t| t.time_us + t.duration_us);
    if end.abs_diff(length) > 2 { wrong("another length") } else { Ok(()) }
}
