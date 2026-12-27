//! One contact sheet: up to twelve pictures scaled into equal cells and tiled into one JPEG by `FFmpeg`'s `concat`
//! and `tile` filters (<https://ffmpeg.org/ffmpeg-filters.html#tile-1>). Both sides stay far under the 2,576 px a
//! vision model reads without downscaling.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use uuid::Uuid;

use crate::SuiteError;
use crate::measure::Scratch;

/// Most pictures on one sheet.
pub(crate) const CELLS: usize = 12;
/// How long tiling one sheet may take.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(30);

/// The cells of a sheet: landscape pictures, or upright ones in narrow cells so that no sheet is mostly black.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// 320x180, three across and four down.
    Wide,
    /// 180x320, six across and two down.
    Tall,
}

impl Shape {
    /// Cells across.
    pub(crate) const fn columns(self) -> u32 {
        match self {
            Self::Wide => 3,
            Self::Tall => 6,
        }
    }

    const fn rows(self) -> u32 {
        match self {
            Self::Wide => 4,
            Self::Tall => 2,
        }
    }

    /// Width and height of one cell.
    pub(crate) const fn cell(self) -> (u32, u32) {
        match self {
            Self::Wide => (320, 180),
            Self::Tall => (180, 320),
        }
    }
}

/// A rectangle of a picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Crop {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) w: u32,
    pub(crate) h: u32,
}

/// One picture to put on a sheet.
#[derive(Debug, Clone)]
pub(crate) struct Picture {
    /// The file as it arrived; `FFmpeg` reads its kind from the bytes.
    pub(crate) bytes: Vec<u8>,
    /// The part of it to use: one tile of a storyboard sheet.
    pub(crate) crop: Option<Crop>,
}

/// The pictures, left to right and then down, as one JPEG. Copies are kept in `folder` while `ffmpeg` reads them,
/// under names the start-up sweep clears.
///
/// # Errors
/// [`SuiteError::Internal`] when `ffmpeg` fails or there is no picture or more than [`CELLS`]; file errors.
pub(crate) async fn tile(
    ffmpeg: &Path,
    folder: &Path,
    shape: Shape,
    pictures: &[Picture],
) -> Result<Vec<u8>, SuiteError> {
    let failed = |why: &str| SuiteError::Internal(format!("The picture sheet could not be made: {why}"));
    if pictures.is_empty() || pictures.len() > CELLS {
        return Err(failed("it takes one to twelve pictures."));
    }
    tokio::fs::create_dir_all(folder).await?;
    let mut copies = Vec::with_capacity(pictures.len());
    for picture in pictures {
        let copy = Scratch(folder.join(format!("{}.sheet.part", Uuid::new_v4())));
        tokio::fs::write(&copy.0, &picture.bytes).await?;
        copies.push(copy);
    }
    let inputs: Vec<&Path> = copies.iter().map(|copy| copy.0.as_path()).collect();
    let child = Command::new(ffmpeg)
        .args(arguments(shape, &inputs, pictures))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed("ffmpeg could not be started."))?;
    // Dropping the child's future kills it.
    let output = tokio::time::timeout(FFMPEG_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| failed("ffmpeg took too long."))??;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failed("ffmpeg could not read the pictures."));
    }
    Ok(output.stdout)
}

/// Each input is cut out, scaled and padded into its cell; the cells are joined in order and tiled.
fn arguments(shape: Shape, inputs: &[&Path], pictures: &[Picture]) -> Vec<OsString> {
    let (width, height) = shape.cell();
    let mut args: Vec<OsString> = ["-nostdin", "-v", "error"].map(OsString::from).to_vec();
    let mut graph = String::new();
    let mut cells = String::new();
    for (i, (input, picture)) in inputs.iter().zip(pictures).enumerate() {
        args.extend(["-protocol_whitelist".into(), "file".into(), "-i".into(), OsString::from(input)]);
        let crop = picture.crop.map_or_else(String::new, |c| format!("crop={}:{}:{}:{},", c.w, c.h, c.x, c.y));
        // Writing into a `String` cannot fail.
        let _ = write!(
            graph,
            "[{i}:v]{crop}scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2,\
             pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuvj420p[c{i}];"
        );
        let _ = write!(cells, "[c{i}]");
    }
    let (count, columns, rows) = (inputs.len(), shape.columns(), shape.rows());
    let _ = write!(graph, "{cells}concat=n={count}:v=1:a=0,tile={columns}x{rows}:padding=2[sheet]");
    args.extend(["-filter_complex".into(), graph.into()]);
    let output = ["-map", "[sheet]", "-frames:v", "1", "-q:v", "4", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"];
    args.extend(output.map(OsString::from));
    args
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;

    /// Stands in for `ffmpeg`: it writes its arguments beside itself and "a sheet" to its output.
    fn program(dir: &Path, script: &str) -> PathBuf {
        let path = dir.join("ffmpeg");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn pictures(n: usize) -> Vec<Picture> {
        (0..n).map(|i| Picture { bytes: format!("picture {i}").into_bytes(), crop: None }).collect()
    }

    #[tokio::test]
    async fn the_pictures_are_tiled_in_order_and_their_copies_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("sheets");
        // Each input must be there while it is read; its contents are printed, so the order can be checked.
        let script = "printf '%s\\n' \"$@\" > \"$0.args\"\n\
                      for a in \"$@\"; do case \"$a\" in *.part) cat \"$a\"; echo;; esac; done";
        let ffmpeg = program(dir.path(), script);
        let mut given = pictures(2);
        given[1].crop = Some(Crop { x: 160, y: 90, w: 160, h: 90 });
        let sheet = tile(&ffmpeg, &folder, Shape::Wide, &given).await.unwrap();
        assert_eq!(String::from_utf8(sheet).unwrap(), "picture 0\npicture 1\n");
        let args = std::fs::read_to_string(dir.path().join("ffmpeg.args")).unwrap();
        assert!(args.contains("[1:v]crop=160:90:160:90,scale=320:180"), "{args}");
        assert!(args.contains("[c0][c1]concat=n=2:v=1:a=0,tile=3x4"), "{args}");
        assert_eq!(args.lines().filter(|line| *line == "-protocol_whitelist").count(), 2);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "the copies are removed");
    }

    #[tokio::test]
    async fn upright_pictures_get_narrow_cells() {
        let dir = tempfile::tempdir().unwrap();
        let ffmpeg = program(dir.path(), "printf '%s\\n' \"$@\"");
        let args = tile(&ffmpeg, &dir.path().join("s"), Shape::Tall, &pictures(1)).await.unwrap();
        let args = String::from_utf8(args).unwrap();
        assert!(args.contains("scale=180:320") && args.contains("tile=6x2"), "{args}");
    }

    #[tokio::test]
    async fn a_failure_or_too_many_pictures_is_an_error_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("sheets");
        let ffmpeg = program(dir.path(), "exit 1");
        for wrong in [pictures(0), pictures(CELLS + 1), pictures(1)] {
            assert!(tile(&ffmpeg, &folder, Shape::Wide, &wrong).await.is_err());
        }
        assert_eq!(std::fs::read_dir(&folder).map_or(0, Iterator::count), 0);
    }

    #[test]
    fn a_full_sheet_stays_small_enough_to_be_read_as_it_is() {
        for shape in [Shape::Wide, Shape::Tall] {
            let (w, h) = shape.cell();
            assert_eq!((shape.columns() * shape.rows()) as usize, CELLS);
            assert!(shape.columns() * (w + 2) < 2576 && shape.rows() * (h + 2) < 2576);
        }
    }
}
