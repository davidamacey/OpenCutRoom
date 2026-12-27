import { describe, expect, it } from 'vitest';
import { snapClipMove, snapPoints, snapToEdge } from './snap';
import { caption, media, timeline, track } from './testFixtures';

const tl = timeline([
  track('v1', 'video', [media('a', 0, 0, 4), media('b', 6, 0, 2, { speed: 0.5 })]),
  track('c1', 'caption', [caption('c', 1, 3)]),
]);

describe('snapPoints', () => {
  it('gathers the start, every clip edge and the extra points, sorted and once each', () => {
    expect(snapPoints(tl, new Set(), [5, 4])).toEqual([0, 1, 3, 4, 5, 6, 10]);
  });

  it('leaves out the edges of the clips being dragged', () => {
    expect(snapPoints(tl, new Set(['b', 'c']))).toEqual([0, 4]);
  });
});

describe('snapToEdge', () => {
  it('snaps to the nearest point within 8 pixels', () => {
    expect(snapToEdge(4.05, [0, 4, 4.2], 100)).toEqual({ snapped: true, value: 4, snapLine: 4 });
  });

  it('keeps the time when every point is farther than 8 pixels', () => {
    expect(snapToEdge(4.2, [0, 4], 100)).toEqual({ snapped: false, value: 4.2, snapLine: null });
  });
});

describe('snapClipMove', () => {
  it('snaps the end of the clip when its start is near nothing', () => {
    expect(snapClipMove(1.96, 2, [0, 4], 100)).toEqual({ snapped: true, value: 2, snapLine: 4 });
  });

  it('prefers the start edge', () => {
    expect(snapClipMove(0.05, 4, [0, 4], 100).value).toBe(0);
  });
});

describe('beats as weaker snap points', () => {
  it('prefers a clip edge over a beat at equal distance', () => {
    expect(snapToEdge(10, [9.95], 100, [10.05]).value).toBe(9.95);
    expect(snapToEdge(10, [10.05], 100, [9.95]).value).toBe(10.05);
  });

  it('takes a beat that is nearer, or alone', () => {
    expect(snapToEdge(10, [9.93], 100, [10.02]).value).toBe(10.02);
    expect(snapToEdge(10, [], 100, [10.05]).value).toBe(10.05);
    expect(snapToEdge(10, [], 100, [10.2]).snapped).toBe(false);
  });

  it('moves a clip onto its end edge over a start beat no nearer', () => {
    // The start is 0.05 from a beat, the end 0.05 from an edge.
    expect(snapClipMove(10, 2, [12.05], 100, [10.05]).value).toBeCloseTo(10.05);
    expect(snapClipMove(10, 2, [11.95], 100, [10.05]).value).toBeCloseTo(9.95);
    expect(snapClipMove(10, 2, [20], 100, [10.05]).value).toBe(10.05);
  });
});
