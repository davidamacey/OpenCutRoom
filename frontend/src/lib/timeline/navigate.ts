// Where the playhead can go and what is under it: edit points, and the clip the keyboard commands act on.
import { clipEnd, type Clip, type Timeline } from '@scarlet/timeline';
import { snapPoints } from './snap';

/** Zero and every edge of a picture or sound clip, in order. Captions and hidden tracks make no edit point. */
export function editPoints(timeline: Timeline): number[] {
  const tracks = timeline.tracks.filter((t) => t.kind !== 'caption' && !t.hidden);
  return snapPoints({ ...timeline, tracks }, []);
}

/** The closest of `times` on a later (`step` 1) or earlier (-1) frame than `time`. */
export function timeBeside(
  times: readonly number[],
  time: number,
  fps: number,
  step: 1 | -1
): number | undefined {
  const here = Math.round(time * fps);
  return times
    .filter((t) => (Math.round(t * fps) - here) * step > 0)
    .sort((a, b) => (a - b) * step)[0];
}

/**
 * The clip showing the frame at `time`: a selected one, else the top visible picture, else the first sound. Captions
 * and unselected adjustment clips are not footage. `wanted` narrows which clips count.
 */
export function clipAtPlayhead(
  timeline: Timeline,
  selected: readonly string[],
  time: number,
  fps: number,
  wanted: (clip: Clip) => boolean = () => true
): Clip | undefined {
  const frame = Math.round(time * fps);
  const under = (kind: 'video' | 'audio') =>
    timeline.tracks
      .filter((t) => t.kind === kind && !t.hidden)
      .flatMap((t) => t.clips)
      .filter(
        (c) =>
          wanted(c) &&
          Math.round(c.timelineIn * fps) <= frame &&
          frame < Math.round(clipEnd(c) * fps)
      );
  // The last video track is drawn on top.
  const playing = [...under('video').reverse(), ...under('audio')];
  return (
    playing.find((c) => selected.includes(c.id)) ?? playing.find((c) => c.kind !== 'adjustment')
  );
}
