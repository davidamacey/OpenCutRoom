import { applyOps, clipEnd, type Timeline, type TimelineOp } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  STILL_SECONDS,
  destination,
  dropStart,
  placeOps,
  soundDestination,
  sourceSpan,
  trackEnd,
} from './placement';
import { asset, media, timeline, track } from './testFixtures';

/** Every clip after the ops as [mediaId, timelineIn, end, sourceIn], track by track. */
function after(
  tl: Timeline,
  ops: TimelineOp[]
): Record<string, [string, number, number, number][]> {
  const rows: Record<string, [string, number, number, number][]> = {};
  for (const t of applyOps(tl, ops).tracks) {
    rows[t.id] = t.clips.map((c) => [
      c.kind === 'media' ? c.mediaId : c.kind,
      c.timelineIn,
      Math.round(clipEnd(c) * 1000) / 1000,
      c.kind === 'media' ? c.sourceIn : 0,
    ]);
  }
  return rows;
}

const talk = asset('talk', 60);
const song = asset('song', 200, 'audio');
const still = asset('still', 0, 'image');

const tl = timeline([
  track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14)]),
  track('a1', 'audio', [media('bed', 0, 0, 20, { mediaId: 'song' })]),
]);

describe('sourceSpan', () => {
  it('takes the marked stretch, the whole file without marks, and a still for a set time', () => {
    expect(sourceSpan(talk, { in: 10, out: 12.5 })).toEqual({ sourceIn: 10, sourceOut: 12.5 });
    expect(sourceSpan(talk, { in: 50 })).toEqual({ sourceIn: 50, sourceOut: 60 });
    expect(sourceSpan(talk, undefined)).toEqual({ sourceIn: 0, sourceOut: 60 });
    expect(sourceSpan(still, undefined)).toEqual({ sourceIn: 0, sourceOut: STILL_SECONDS });
  });

  it('has nothing to place for an empty stretch or a file of unknown length', () => {
    expect(sourceSpan(talk, { in: 12, out: 12 })).toBeNull();
    expect(sourceSpan({ ...talk, duration: undefined }, undefined)).toBeNull();
  });
});

describe('destination', () => {
  it('uses the track asked for when it fits, else the first of the right kind', () => {
    expect(destination(tl, talk, 'v1')).toEqual({ trackId: 'v1' });
    expect(destination(tl, song, undefined)).toEqual({ trackId: 'a1' });
    expect(destination(tl, talk, 'a1')).toBeNull();
  });

  it('passes over a locked track', () => {
    const locked = timeline([{ ...track('v1', 'video'), locked: true }, track('v2', 'video')]);
    expect(destination(locked, talk, undefined)).toEqual({ trackId: 'v2' });
  });

  it('puts detached sound on the first audio track free there, else a new one', () => {
    expect(soundDestination(tl, { start: 30, end: 32 })).toEqual({ trackId: 'a1' });
    expect(soundDestination(tl, { start: 2, end: 4 })).toMatchObject({
      create: { kind: 'audio', name: 'Audio 2' },
    });
  });

  it('makes a track when the timeline has none of that kind', () => {
    const target = destination(timeline([track('a1', 'audio')]), talk, undefined);
    expect(target).toMatchObject({ create: { kind: 'video', clips: [] } });
  });
});

describe('placeOps', () => {
  const span = { sourceIn: 30, sourceOut: 32 };

  it('overwrites: the new clip replaces what was there, nothing moves', () => {
    const { ops, clipId } = placeOps(tl, {
      asset: talk,
      span,
      at: 3,
      mode: 'overwrite',
      target: { trackId: 'v1' },
    });
    expect(ops).toEqual([
      { op: 'overwriteClip', trackId: 'v1', clip: expect.objectContaining({ id: clipId }) },
    ]);
    expect(after(tl, ops)).toEqual({
      v1: [
        ['m1', 0, 3, 0],
        ['talk', 3, 5, 30],
        ['m1', 5, 8, 11],
      ],
      a1: [['song', 0, 20, 0]],
    });
  });

  it('inserts: splits the clip there and pushes the rest later, leaving a music bed whole', () => {
    const { ops } = placeOps(tl, {
      asset: talk,
      span,
      at: 2,
      mode: 'insert',
      target: { trackId: 'v1' },
    });
    expect(ops).toEqual([
      { op: 'insertClip', trackId: 'v1', clip: expect.anything(), trackIds: ['v1'] },
    ]);
    expect(after(tl, ops)).toEqual({
      v1: [
        ['m1', 0, 2, 0],
        ['talk', 2, 4, 30],
        ['m1', 4, 6, 2],
        ['m1', 6, 10, 10],
      ],
      a1: [['song', 0, 20, 0]],
    });
  });

  it('inserts on a track that is still to be made, after making it', () => {
    const target = destination(timeline([]), song, undefined)!;
    const { ops, clipId } = placeOps(timeline([]), {
      asset: song,
      span: { sourceIn: 0, sourceOut: 5 },
      at: 0,
      mode: 'insert',
      target,
    });
    expect(ops[0]).toMatchObject({ op: 'addTrack' });
    const made = applyOps(timeline([]), ops).tracks[0]!;
    expect(made.clips.map((c) => [c.id, c.timelineIn, clipEnd(c)])).toEqual([[clipId, 0, 5]]);
  });

  it('leaves a locked track out of an insert', () => {
    const held = timeline([tl.tracks[0], { ...track('a2', 'audio'), locked: true }]);
    const { ops } = placeOps(held, {
      asset: talk,
      span,
      at: 2,
      mode: 'insert',
      target: { trackId: 'v1' },
    });
    expect(ops[0]).toMatchObject({ op: 'insertClip', trackIds: ['v1'] });
  });

  it('puts the sound of footage on its own track, linked to the silent picture', () => {
    const { ops, clipId } = placeOps(tl, {
      asset: talk,
      span,
      at: 30,
      mode: 'overwrite',
      target: { trackId: 'v1' },
      sound: { trackId: 'a1' },
    });
    const out = applyOps(tl, ops);
    const picture = out.tracks[0].clips.find((c) => c.id === clipId)!;
    const sound = out.tracks[1].clips.find((c) => c.kind === 'media' && c.mediaId === 'talk')!;
    expect(picture).toMatchObject({ volume: 0, timelineIn: 30 });
    expect(sound).toMatchObject({ volume: 1, timelineIn: 30, sourceIn: 30, sourceOut: 32 });
    expect(picture.link).toBeTruthy();
    expect(sound.link).toBe(picture.link);
  });

  it('inserts picture and sound together, opening the gap on both tracks', () => {
    const { ops } = placeOps(tl, {
      asset: talk,
      span,
      at: 2,
      mode: 'insert',
      target: { trackId: 'v1' },
      sound: { create: track('a9', 'audio') },
    });
    expect(ops.map((o) => o.op)).toEqual(['addTrack', 'insertClip', 'overwriteClip']);
    const out = applyOps(tl, ops);
    expect(out.tracks.find((t) => t.id === 'a9')?.clips.map((c) => c.timelineIn)).toEqual([2]);
  });

  it('places a sound file or a still as one clip, with or without a sound track asked for', () => {
    const one = placeOps(tl, {
      asset: still,
      span,
      at: 30,
      mode: 'overwrite',
      target: { trackId: 'v1' },
      sound: { trackId: 'a1' },
    });
    expect(one.ops).toHaveLength(1);
  });

  it('appends after the last clip of the track', () => {
    expect(trackEnd(tl, { trackId: 'v1' })).toBe(8);
    expect(trackEnd(tl, { create: track('v2', 'video') })).toBe(0);
  });
});

describe('dropStart', () => {
  const points = [0, 4, 8];

  it('turns the pointer into a start time, never before zero', () => {
    expect(dropStart(150, 50, 2, null)).toEqual({ at: 3, snapLine: null });
    expect(dropStart(-20, 50, 2, null)).toEqual({ at: 0, snapLine: null });
  });

  it('snaps the dropped clip by its start, else by its end, within eight pixels', () => {
    expect(dropStart(205, 50, 2, points)).toEqual({ at: 4, snapLine: 4 });
    // Ends at 7.9 s: two pixels from 8.
    expect(dropStart(295, 50, 2, points)).toEqual({ at: 6, snapLine: 8 });
    expect(dropStart(300 - 100, 50, 2, [])).toEqual({ at: 4, snapLine: null });
  });
});
