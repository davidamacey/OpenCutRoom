// SMPTE timecode, HH:MM:SS:FF, labelled by the engine's own functions so it reads as the exported EDL does:
// drop-frame (with a `;`) at 29.97 and 59.94.
import {
  exactRate,
  framesTimecode,
  isDropFrameRate,
  timecodeFrames,
  type ExactRate,
} from '@scarlet/timeline';

/** The rate timecode counts at: the standard rate the project runs at, else its frames per second rounded. */
function countingRate(fps: number): ExactRate {
  const { rate, standard } = exactRate(fps);
  return standard ? rate : { num: Math.max(1, Math.round(fps)), den: 1 };
}

/** The timecode of the frame showing at `seconds`. A bad time reads as zero. */
export function timecode(seconds: number, fps: number): string {
  const rate = countingRate(fps);
  // A frame boundary can come out of floating point just below itself.
  const frames = Number.isFinite(seconds) ? Math.floor(seconds * fps + 1e-4) : 0;
  return framesTimecode(Math.max(0, frames), rate, isDropFrameRate(rate));
}

/** Digits typed without separators are read in pairs from the right: 1000 is ten seconds. */
function fields(text: string): number[] | null {
  const parts = /^\d+$/.test(text)
    ? (text.match(/\d{1,2}(?=(\d{2})*$)/g) ?? [])
    : text.split(/[:;.]/);
  if (!parts.length || parts.length > 4 || !parts.every((p) => /^\d+$/.test(p))) return null;
  return [0, 0, 0, 0, ...parts.map(Number)].slice(-4);
}

/**
 * The time a typed entry names, as Final Cut reads it: a timecode filled from the frames up (`1:00` is one second), or
 * with `+` or `-` a move from `from`. Null for anything else.
 */
export function timecodeTarget(text: string, fps: number, from: number): number | null {
  const [, sign, digits = ''] = /^\s*([+-]?)(.*?)\s*$/.exec(text) ?? [];
  const read = fields(digits);
  if (!read) return null;
  const rate = countingRate(fps);
  const nominal = Math.round(rate.num / rate.den);
  const [h, m, s, f] = read as [number, number, number, number];
  const count = (h * 3600 + m * 60 + s) * nominal + f;
  if (sign) {
    const moved = Math.round(from * fps) + (sign === '-' ? -count : count);
    return Math.max(0, moved) / fps;
  }
  // Carried into range, then read back as the label it is: drop-frame skips numbers.
  const label = framesTimecode(count, rate, false);
  const frames = timecodeFrames(
    isDropFrameRate(rate) ? label.replace(/:(\d+)$/, ';$1') : label,
    rate
  );
  return frames === undefined ? null : frames / fps;
}
