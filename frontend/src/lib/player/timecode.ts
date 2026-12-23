import { formatTimecode } from '@scarlet/timeline';

/** `m:ss.ff`, the time and the frame within its second, as the timeline writes it. A bad time reads as zero. */
export function timecode(seconds: number, fps: number): string {
  return formatTimecode(Number.isFinite(seconds) ? seconds : 0, fps);
}
