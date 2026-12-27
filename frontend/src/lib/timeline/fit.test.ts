import {
  applyOps,
  clipEnd,
  findClipLocation,
  type MediaClip,
  type Timeline,
} from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { TimelineController } from './controller.svelte';
import { fillOps, replaceOps, replaceWithSource, type Fitted } from './fit';
import { asset, assets, media, timeline, track } from './testFixtures';
import { toast } from '#lib/stores/toast.svelte.js';

vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

beforeEach(() => vi.clearAllMocks());

const known = assets(
  asset('m1', 100),
  asset('m2', 20),
  { ...asset('mute', 20), hasAudio: false },
  asset('pic', 0, 'image'),
  asset('song', 60, 'audio')
);
const other = known.get('m2')!;

const ran = (tl: Timeline, fitted: Fitted): Timeline => {
  if ('problem' in fitted) throw new Error(fitted.problem);
  return applyOps(tl, fitted.ops);
};
const clip = (tl: Timeline, id: string) => findClipLocation(tl, id)!.clip as MediaClip;

const effects = [{ type: 'blur', params: { radius: 2 }, enabled: true }];
const one = timeline([
  track('v1', 'video', [media('a', 2, 10, 18, { speed: 2, effects, opacity: 0.5 })]),
]);

describe('replaceOps', () => {
  it('keeps the length, speed and effects, starting at the in mark', () => {
    const after = clip(ran(one, replaceOps(one, 'a', other, { in: 3 }, 'replace')), 'a');
    expect(after).toMatchObject({ mediaId: 'm2', sourceIn: 3, sourceOut: 11, speed: 2 });
    expect(after).toMatchObject({ timelineIn: 2, opacity: 0.5, effects: [{ type: 'blur' }] });
    expect(clipEnd(after)).toBe(6);
  });

  it('refuses a source too short for the clip', () => {
    const fitted = replaceOps(one, 'a', other, { in: 15 }, 'replace');
    expect(fitted).toEqual({
      problem:
        'm2.mp4 has 5.0 s from there, and the clip needs 8.0 s. Use Fit to fill, or mark earlier.',
    });
  });

  it('refuses sound on a picture track and a locked track', () => {
    expect(replaceOps(one, 'a', known.get('song')!, undefined, 'replace')).toHaveProperty(
      'problem'
    );
    const locked = timeline([{ ...one.tracks[0], locked: true }]);
    expect(replaceOps(locked, 'a', other, undefined, 'replace')).toHaveProperty('problem');
  });

  it('replaces the linked sound of the same recording, offset and all', () => {
    const tl = timeline([
      track('v1', 'video', [media('a', 4, 10, 14, { link: 'L', volume: 0 })]),
      track('a1', 'audio', [media('s', 3, 9, 14, { link: 'L' })]),
    ]);
    const after = ran(tl, replaceOps(tl, 'a', other, { in: 5 }, 'replace'));
    expect(clip(after, 'a')).toMatchObject({ mediaId: 'm2', sourceIn: 5, sourceOut: 9 });
    expect(clip(after, 's')).toMatchObject({ mediaId: 'm2', sourceIn: 4, sourceOut: 9, link: 'L' });
    expect(replaceOps(tl, 'a', known.get('mute')!, undefined, 'replace')).toHaveProperty('problem');
  });

  it('fit to fill plays the marked stretch in the clip time', () => {
    const after = clip(ran(one, replaceOps(one, 'a', other, { in: 2, out: 14 }, 'fit')), 'a');
    expect(after).toMatchObject({ mediaId: 'm2', sourceIn: 2, sourceOut: 14, speed: 3 });
    expect(clipEnd(after)).toBe(6);
  });

  it('fit to fill takes off a speed ramp and a freeze frame', () => {
    const tl = timeline([
      track('v1', 'video', [
        media('a', 0, 0, 4, { speedKeyframes: [{ time: 0, speed: 2, ease: 'linear' }] }),
        media('b', 10, 1, 3, { freezeFrame: true }),
      ]),
    ]);
    const a = clip(ran(tl, replaceOps(tl, 'a', other, undefined, 'fit')), 'a');
    expect(a.speedKeyframes).toBeUndefined();
    expect(a.speed).toBe(10);
    const b = clip(ran(tl, replaceOps(tl, 'b', other, { in: 0, out: 4 }, 'fit')), 'b');
    expect(b.freezeFrame).toBeUndefined();
    expect(b.speed).toBe(2);
  });

  it('fit refuses past the speed limits', () => {
    const short = timeline([track('v1', 'video', [media('a', 0, 0, 0.5)])]);
    expect(replaceOps(short, 'a', other, undefined, 'fit')).toEqual({
      problem: 'Fitting m2.mp4 would play it at 40x; the engine allows 0.1x to 32x.',
    });
    const long = timeline([track('v1', 'video', [media('a', 0, 0, 30)])]);
    expect(replaceOps(long, 'a', other, { in: 0, out: 1 }, 'fit')).toHaveProperty('problem');
  });

  it('fit holds a still for the clip time', () => {
    const after = clip(ran(one, replaceOps(one, 'a', known.get('pic')!, {}, 'fit')), 'a');
    expect(after).toMatchObject({ mediaId: 'pic', speed: 1 });
    expect(clipEnd(after)).toBe(6);
  });
});

describe('fillOps', () => {
  const gap = timeline([track('v1', 'video', [media('a', 0, 0, 2), media('b', 6, 0, 2)])]);

  it('fills a stretch with the marked source at the speed that fits', () => {
    const fitted = fillOps(gap, other, { in: 4, out: 6 }, { start: 2, end: 6 }, { trackId: 'v1' });
    const clips = ran(gap, fitted).tracks[0].clips;
    expect(clips.map((c) => [c.timelineIn, clipEnd(c)])).toEqual([
      [0, 2],
      [2, 6],
      [6, 8],
    ]);
    expect(clips[1]).toMatchObject({ sourceIn: 4, sourceOut: 6, speed: 0.5 });
  });

  it('refuses past the speed limits', () => {
    const fitted = fillOps(gap, other, { in: 0, out: 1 }, { start: 2, end: 22 }, { trackId: 'v1' });
    expect(fitted).toHaveProperty('problem');
  });
});

describe('replaceWithSource', () => {
  const setup = () => {
    const commit = vi.fn().mockResolvedValue(true);
    const controller = {
      base: one,
      media: known,
      linking: true,
      soundApart: false,
      selectedGap: null,
      commit,
      session: {
        sourceMediaId: null as string | null,
        selectedClipIds: ['a'],
        range: null,
        source: { marksOf: () => ({ in: 0 }) },
      },
    } as unknown as TimelineController;
    return { controller, commit };
  };

  it('asks for a source file', async () => {
    const { controller, commit } = setup();
    await replaceWithSource(controller, 'replace');
    expect(toast.error).toHaveBeenCalledWith('Open a file in the source monitor first.');
    expect(commit).not.toHaveBeenCalled();
  });

  it('saves one edit on the selected clip', async () => {
    const { controller, commit } = setup();
    controller.session.sourceMediaId = 'm2';
    await replaceWithSource(controller, 'replace');
    expect(commit).toHaveBeenCalledWith(expect.any(Array), 'Replace with m2.mp4');
  });
});
