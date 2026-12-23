import { formatTime } from '#lib/format.js';

/** `m:ss:ff`: the time and the frame within its second. */
export function timecode(seconds: number, fps: number): string {
  const t = Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
  // A frame boundary can arrive a hair below itself (0.1 + 0.2), so allow a thousandth of a frame.
  const whole = Math.floor(t + 0.001 / fps);
  const frame = Math.max(0, Math.floor((t - whole) * fps + 0.001));
  return `${formatTime(whole)}:${String(frame).padStart(2, '0')}`;
}
