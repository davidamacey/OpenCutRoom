import { describe, expect, it } from 'vitest';
import { replayOnCopy, type Timeline } from '@scarlet/timeline';
import { dragOps, type Gesture } from './drag';
import { adjustment, asset, assets, FPS, media, timeline, track } from './testFixtures';
import { trimFrames } from './trimView';

// Three meeting clips of one 60 s file, each showing a different part of it.
const base = timeline([
  track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24), media('c', 8, 30, 34)]),
]);
const ctx = { timeline: base, media: assets(asset('m1', 60)), fps: FPS };
const frame = 1 / FPS;

const gesture = (tool: Gesture['tool'], zone: Gesture['zone'], clipId = 'b'): Gesture => ({
  tool,
  zone,
  clipId,
  ids: [clipId],
});

/** The two frames of `b` dragged by `delta` seconds, as the view shows them mid-drag. */
function dragged(g: Gesture, delta: number) {
  const { ops } = dragOps(ctx, g, { delta, target: null }, null);
  const after: Timeline = replayOnCopy(base, ops);
  return trimFrames(base, after, g, FPS)!;
}

const times = (view: ReturnType<typeof dragged>) =>
  view.sides.map((s) => (s.picture?.kind === 'media' ? +s.picture.time.toFixed(3) : null));
const at = (...seconds: number[]) => seconds.map((s) => +s.toFixed(3));

describe('trimFrames', () => {
  it('ripple on the tail: the new last frame, then the next clip’s first', () => {
    expect(times(dragged(gesture('ripple', 'tail'), -1))).toEqual(at(23 - frame, 30));
  });

  it('ripple on the head: the previous clip’s last frame, then the new first', () => {
    expect(times(dragged(gesture('ripple', 'head'), 1))).toEqual(at(14 - frame, 21));
  });

  it('roll: both sides of the cut as it moves', () => {
    expect(times(dragged(gesture('roll', 'tail'), 1))).toEqual(at(25 - frame, 31));
    expect(times(dragged(gesture('roll', 'head'), -1))).toEqual(at(13 - frame, 19));
  });

  it('slip: the clip’s own new first and last frames', () => {
    const view = dragged(gesture('slip', 'body'), 2);
    expect(times(view)).toEqual(at(18, 22 - frame));
    expect(view.sides.map((s) => s.label)).toEqual(['First frame', 'Last frame']);
  });

  it('slide: the last frame before the clip and the first after it', () => {
    expect(times(dragged(gesture('slide', 'body'), 1))).toEqual(at(15 - frame, 31));
  });

  it('shows the clips as they are before the pointer has moved', () => {
    expect(times(trimFrames(base, base, gesture('roll', 'tail'), FPS)!)).toEqual(
      at(24 - frame, 30)
    );
  });

  it('has no frame for a side with no clip against the edge', () => {
    const view = trimFrames(base, base, gesture('ripple', 'tail', 'c'), FPS)!;
    expect(view.sides[1].picture).toBeNull();
  });

  it('follows the linked picture when the sound is what is dragged', () => {
    const linked = timeline([
      track('v1', 'video', [media('v', 0, 10, 14, { link: 'l' })]),
      track('a1', 'audio', [media('s', 0, 10, 14, { link: 'l' })]),
    ]);
    const view = trimFrames(linked, linked, gesture('ripple', 'tail', 's'), FPS)!;
    expect(times(view)[0]).toBe(+(14 - frame).toFixed(3));
  });

  it('is off for an adjustment clip, which has no picture to compare', () => {
    const graded = timeline([...base.tracks, track('v9', 'video', [adjustment('look', 1, 5)])]);
    expect(trimFrames(graded, graded, gesture('ripple', 'tail', 'look'), FPS)).toBeNull();
  });

  it('is off for a plain trim, a move, sound alone and a roll with no cut', () => {
    expect(trimFrames(base, base, gesture('select', 'tail'), FPS)).toBeNull();
    expect(trimFrames(base, base, gesture('ripple', 'body'), FPS)).toBeNull();
    expect(trimFrames(base, base, gesture('slip', 'head'), FPS)).toBeNull();
    expect(trimFrames(base, base, gesture('roll', 'tail', 'c'), FPS)).toBeNull();
    const sound = timeline([track('a1', 'audio', [media('s', 0, 0, 4)])]);
    expect(trimFrames(sound, sound, gesture('slip', 'body', 's'), FPS)).toBeNull();
  });
});
