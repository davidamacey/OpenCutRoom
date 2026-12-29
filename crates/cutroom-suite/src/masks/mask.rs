//! The mask of one subject in one frame, as run lengths.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::MaskError;

/// The longest side of a mask, in pixels.
const MAX_SIDE: u32 = 16_384;

/// One bit a pixel as run lengths, in the form COCO calls uncompressed: the pixels are taken **column by column**, each
/// from top to bottom, the columns from left to right; `counts` are the lengths of the runs, the first **outside** the
/// subject (0 when the first pixel is in it), then inside, outside and so on, as plain numbers. They add up to
/// `height * width`, the size of the picture as displayed. No run but the first is 0.
///
/// A [`Mask`] always holds to this: one that does not cannot be made or read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "Raw")]
pub struct Mask {
    #[schema(minimum = 1, maximum = 16384)]
    height: u32,
    #[schema(minimum = 1, maximum = 16384)]
    width: u32,
    #[schema(min_items = 1)]
    counts: Vec<u32>,
}

#[derive(Deserialize)]
struct Raw {
    height: u32,
    width: u32,
    counts: Vec<u32>,
}

impl TryFrom<Raw> for Mask {
    type Error = MaskError;

    fn try_from(raw: Raw) -> Result<Self, MaskError> {
        Self::new(raw.height, raw.width, raw.counts)
    }
}

impl Mask {
    /// A mask of these runs.
    ///
    /// # Errors
    /// [`MaskError::BadAnswer`] when they are not the runs of a picture of this size.
    pub fn new(height: u32, width: u32, counts: Vec<u32>) -> Result<Self, MaskError> {
        let side = 1..=MAX_SIDE;
        if !side.contains(&height) || !side.contains(&width) {
            return Err(MaskError::BadAnswer(format!("a mask of {width} by {height} pixels")));
        }
        if counts.iter().skip(1).any(|run| *run == 0) {
            return Err(MaskError::BadAnswer("a mask with an empty run".into()));
        }
        let (covered, pixels) =
            (counts.iter().map(|run| u64::from(*run)).sum::<u64>(), u64::from(height) * u64::from(width));
        if covered != pixels {
            return Err(MaskError::BadAnswer(format!("a mask whose runs cover {covered} of {pixels} pixels")));
        }
        Ok(Self { height, width, counts })
    }

    /// Pixels from top to bottom.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Pixels from left to right.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The run lengths, the first outside the subject.
    #[must_use]
    pub fn counts(&self) -> &[u32] {
        &self.counts
    }
}
