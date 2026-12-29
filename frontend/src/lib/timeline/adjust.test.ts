// An adjustment clip goes over the picture for a stretch, and the everyday edits under it leave it alone.
import { applyOps, clipEnd, findClipLocation, type Timeline } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { adjustmentDoes, adjustOps, adjustSpan, DEFAULT_S, shownAdjustments } from './adjust';
import { rippleDeleteOps, splitOps } from './edits';
import { clipAtPlayhead } from './navigate';
import { adjustment, asset, assets, caption, FPS, media, timeline, track } from './testFixtures';
import { toPlayheadOps } from './trim';

const cut = timeline([
  track('v1', 'video', [media('a', 0, 0, 10), media('b', 10, 20, 30)]),
  track('v2', 'video', [media('over', 4, 0, 2)]),
  track('a1', 'audio', [media('s', 0, 0, 30)]),
  track('c1', 'caption', [caption('c', 1, 3)]),
]);

describe('what an adjustment clip does', () => {
  const look = (extra: object = {}) =>
    adjustment('look', 0, 10, { effects: [], ...extra } as never);
  const shown = (extra: object) =>
    shownAdjustments(timeline([track('v2', 'video', [look(extra)])])).length;

  it('is named, and counts when it changes the picture', () => {
    expect(adjustmentDoes(look())).toEqual([]);
    expect(shown({})).toBe(0);
    const all = { transform: { scale: 2 }, mask: { shape: 'circle' }, blendMode: 'screen' };
    expect(adjustmentDoes(look(all))).toEqual(['Transform', 'Screen blend', 'Mask']);
    expect(shown({ transform: { scale: 2 } })).toBe(1);
    expect(shown({ mask: { shape: 'circle' } }), 'a mask alone changes nothing').toBe(0);
    expect(shown({ blendMode: 'add', enabled: false })).toBe(0);
  });
});

describe('adjustSpan', () => {
  it('is the marked range, else the pictures selected, else a few seconds from the playhead', () => {
    const range = { start: 3, end: 7 };
    expect(adjustSpan(cut, { range, selected: ['b'], playhead: 1, fps: FPS })).toEqual(range);
    expect(adjustSpan(cut, { range: null, selected: ['b'], playhead: 1, fps: FPS })).toEqual({
      start: 10,
      end: 20,
    });
    expect(
      adjustSpan(cut, { range: null, selected: ['over', 'b', 's'], playhead: 1, fps: FPS })
    ).toEqual({ start: 4, end: 20 });
    expect(adjustSpan(cut, { range: null, selected: ['c'], playhead: 1, fps: FPS })).toEqual({
      start: 1,
      end: 1 + DEFAULT_S,
    });
  });

  it('ends with the last picture, so it never makes the video longer, and is nothing past it', () => {
    const at = (playhead: number) =>
      adjustSpan(cut, { range: null, selected: [], playhead, fps: FPS });
    expect(at(18)).toEqual({ start: 18, end: 20 });
    expect(at(20)).toBeNull();
    const range = { start: 15, end: 28 };
    expect(adjustSpan(cut, { range, selected: [], playhead: 0, fps: FPS })?.end).toBe(20);
  });
});

describe('adjustOps', () => {
  const lay = (tl: Timeline, start: number, end: number) => {
    const { ops, clipId } = adjustOps(tl, { start, end });
    const next = applyOps(tl, ops);
    return { ops, next, at: findClipLocation(next, clipId)! };
  };

  it('goes over every picture playing then, on a track of its own when none is free', () => {
    const { ops, next, at } = lay(cut, 0, 20);
    expect(ops.map((o) => o.op)).toEqual(['addTrack', 'overwriteClip']);
    expect(next.tracks.findLastIndex((t) => t.kind === 'video')).toBe(
      next.tracks.indexOf(at.track)
    );
    expect(at.clip).toMatchObject({
      kind: 'adjustment',
      timelineIn: 0,
      timelineOut: 20,
      effects: [],
      opacity: 1,
    });
  });

  it('uses a track above with room, and touches nothing on it', () => {
    const { at, next } = lay(cut, 8, 12);
    expect(at.track.id).toBe('v2');
    expect(findClipLocation(next, 'over')!.clip).toEqual(findClipLocation(cut, 'over')!.clip);
  });

  it('never goes on the first video track, where nothing is under it', () => {
    const gap = timeline([track('v1', 'video', [media('a', 0, 0, 2), media('b', 8, 0, 2)])]);
    expect(lay(gap, 3, 6).at.track.id).not.toBe('v1');
  });
});

describe('editing under a look over the whole video', () => {
  const graded = timeline([
    ...cut.tracks.slice(0, 2),
    track('v3', 'video', [adjustment('look', 0, 20)]),
    ...cut.tracks.slice(2),
  ]);
  const ctx = {
    timeline: graded,
    media: assets(asset('m1', 100)),
    fps: FPS,
  } as Parameters<typeof toPlayheadOps>[0];
  const look = (tl: Timeline) =>
    tl.tracks.flatMap((t) => t.clips.filter((c) => c.kind === 'adjustment'));

  it('acts on the picture under the playhead, and on the look only when it is selected', () => {
    expect(clipAtPlayhead(graded, [], 5, FPS)?.id).toBe('over');
    expect(clipAtPlayhead(graded, ['look'], 5, FPS)?.id).toBe('look');
    const trimmed = applyOps(graded, toPlayheadOps(ctx, [], 5, 'tail', false));
    expect(look(trimmed)).toEqual(look(graded));
    const own = applyOps(graded, toPlayheadOps(ctx, ['look'], 5, 'tail', false));
    expect(clipEnd(look(own)[0]!)).toBe(5);
  });

  it('is not cut by a split of what plays under it', () => {
    expect(look(applyOps(graded, splitOps(graded, [], 5, FPS)))).toHaveLength(1);
    expect(look(applyOps(graded, splitOps(graded, ['look'], 5, FPS)))).toHaveLength(2);
  });

  it('gets shorter with a stretch deleted and closed up under it, so it covers the same pictures', () => {
    const short = timeline([
      track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14), media('c', 8, 20, 30)]),
      track('v2', 'video', [adjustment('look', 0, 10)]),
    ]);
    const next = applyOps(short, rippleDeleteOps(short, ['b'], null));
    expect(look(next).map((c) => [c.timelineIn, clipEnd(c)])).toEqual([[0, 6]]);
  });
});
