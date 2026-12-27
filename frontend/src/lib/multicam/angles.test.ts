// The angle viewer's reading of the tracks Scarlet's multicam sync makes, built here by Scarlet's own builder.
import {
  applyOps,
  buildMulticamTimeline,
  clipEnd,
  type MediaClip,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { asset } from '#lib/timeline/testFixtures.js';
import { onAir, readAngles, shotAt, switchOps } from './angles';

const media = [asset('wide', 60), asset('host', 60), asset('guest', 60)];
const settings = { fps: 30, width: 1920, height: 1080 };

const synced = (cameras = [{ mediaId: 'wide' }, { mediaId: 'host' }]): Timeline =>
  buildMulticamTimeline(
    'p1',
    cameras.map((c) => ({ name: c.mediaId, duration: 60, offset: 0, ...c }))
  ).timeline;

const angle = (timeline: Timeline, mediaId: string) =>
  readAngles(timeline).find((a) => a.mediaId === mediaId)!;

const cut = (timeline: Timeline, mediaId: string, at: number): TimelineOp[] =>
  switchOps(timeline, media, settings, angle(timeline, mediaId), at);

const switched = (timeline: Timeline, mediaId: string, at: number): Timeline =>
  applyOps(timeline, cut(timeline, mediaId, at));

/** Program as [camera, start, end], to the millisecond. */
const program = (timeline: Timeline) =>
  (timeline.tracks.find((t) => t.id === 'v1')!.clips as MediaClip[]).map((c) => [
    c.mediaId,
    Number(c.timelineIn.toFixed(3)),
    Number(clipEnd(c).toFixed(3)),
  ]);

const sound = (timeline: Timeline) => timeline.tracks.filter((t) => t.kind === 'audio');

describe('readAngles', () => {
  it('lists the cameras of the synced tracks in their order, with their names', () => {
    const timeline = synced([{ mediaId: 'wide' }, { mediaId: 'host' }, { mediaId: 'guest' }]);
    expect(readAngles(timeline).map((a) => [a.mediaId, a.name])).toEqual([
      ['wide', 'wide'],
      ['host', 'host'],
      ['guest', 'guest'],
    ]);
  });

  it('finds none on a timeline that was not synced', () => {
    const timeline = synced();
    const plain = { ...timeline, tracks: timeline.tracks.filter((t) => !t.id.startsWith('mc_')) };
    expect(readAngles(plain)).toEqual([]);
  });
});

describe('switching', () => {
  it('cuts at the playhead and moves no sound', () => {
    const timeline = synced();
    const after = switched(timeline, 'host', 10);
    expect(program(after)).toEqual([
      ['wide', 0, 10],
      ['host', 10, 60],
    ]);
    expect(sound(after)).toEqual(sound(timeline));
    expect(onAir(after, 9)).toBe('wide');
    expect(onAir(after, 10)).toBe('host');
  });

  it('adds no cut when the playhead is on one', () => {
    const once = switched(
      synced([{ mediaId: 'wide' }, { mediaId: 'host' }, { mediaId: 'guest' }]),
      'host',
      10
    );
    expect(program(switched(once, 'guest', 10))).toEqual([
      ['wide', 0, 10],
      ['guest', 10, 60],
    ]);
  });

  it('runs to the next cut only', () => {
    const three = synced([{ mediaId: 'wide' }, { mediaId: 'host' }, { mediaId: 'guest' }]);
    const two = switched(three, 'host', 20);
    expect(program(switched(two, 'guest', 10))).toEqual([
      ['wide', 0, 10],
      ['guest', 10, 20],
      ['host', 20, 60],
    ]);
  });

  it('makes nothing for the camera already on screen', () => {
    expect(cut(synced(), 'wide', 10)).toEqual([]);
  });

  it('means the next shot when the playhead is a frame or two before its cut', () => {
    const three = synced([{ mediaId: 'wide' }, { mediaId: 'host' }, { mediaId: 'guest' }]);
    const two = switched(three, 'host', 20);
    expect(program(switched(two, 'guest', 20 - 1 / 30))).toEqual([
      ['wide', 0, 20],
      ['guest', 20, 60],
    ]);
  });

  it.each([5.0165, 5.017])('takes a cut between two frames, at %s, as it is', (at) => {
    const jumped = applyOps(synced(), [{ op: 'rippleDelete', start: at, end: at + 0.1 }]);
    expect(program(switched(jumped, 'host', at))).toEqual([
      ['wide', 0, Number(at.toFixed(3))],
      ['host', Number(at.toFixed(3)), 59.9],
    ]);
  });

  it('stops where the chosen camera stops', () => {
    const short = buildMulticamTimeline('p1', [
      { mediaId: 'wide', duration: 60, offset: 0 },
      { mediaId: 'host', duration: 30, offset: 0 },
    ]).timeline;
    expect(program(switched(short, 'host', 10))).toEqual([
      ['wide', 0, 10],
      ['host', 10, 30],
      ['wide', 30, 60],
    ]);
  });

  it('says when the chosen camera has no picture there', () => {
    const late = synced([{ mediaId: 'wide' }, { mediaId: 'host', offset: 20 } as never]);
    expect(() => cut(late, 'host', 5)).toThrow('host has no picture at this point.');
  });
});

describe('the grade of a camera', () => {
  const grade = { type: 'exposure' as const, params: { stops: 0.5 } };
  /** Host is on screen from 10 s and graded there; its angle track is not. */
  const graded = () => {
    const timeline = switched(synced(), 'host', 10);
    const shot = timeline.tracks.find((t) => t.id === 'v1')!.clips[1]!;
    return applyOps(timeline, [{ op: 'updateClip', clipId: shot.id, patch: { effects: [grade] } }]);
  };
  const grades = (timeline: Timeline) =>
    (timeline.tracks.find((t) => t.id === 'v1')!.clips as MediaClip[]).map((c) => [
      c.mediaId,
      Number(c.timelineIn.toFixed(3)),
      c.effects.map((e) => e.type),
    ]);

  it('goes with the camera when it is switched to again', () => {
    const away = switched(graded(), 'wide', 30);
    expect(grades(switched(away, 'host', 40))).toEqual([
      ['wide', 0, []],
      ['host', 10, ['exposure']],
      ['wide', 30, []],
      ['host', 40, ['exposure']],
    ]);
  });

  it('is not put on another camera', () => {
    expect(grades(switched(graded(), 'wide', 30)).at(-1)).toEqual(['wide', 30, []]);
  });
});

describe('after a dialogue cut', () => {
  const dialogue = () => applyOps(synced(), [{ op: 'rippleDelete', start: 5, end: 10 }]);

  it('shows each angle at the footage that now plays there', () => {
    const timeline = dialogue();
    expect(shotAt(angle(timeline, 'host'), 4)).toEqual({ time: 4, speed: 1 });
    expect(shotAt(angle(timeline, 'host'), 7)).toEqual({ time: 12, speed: 1 });
    expect(shotAt(angle(timeline, 'host'), 56)).toBeNull();
  });

  it('switches to the footage that plays there', () => {
    const after = switched(dialogue(), 'host', 7);
    const last = after.tracks.find((t) => t.id === 'v1')!.clips.at(-1) as MediaClip;
    expect([last.mediaId, last.timelineIn, last.sourceIn]).toEqual(['host', 7, 12]);
  });

  it('gives a late camera its own clock', () => {
    const timeline = synced([{ mediaId: 'wide' }, { mediaId: 'host', offset: 2 } as never]);
    expect(shotAt(angle(timeline, 'host'), 10)).toEqual({ time: 8, speed: 1 });
  });
});
