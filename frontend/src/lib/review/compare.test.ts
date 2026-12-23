import { describe, expect, it } from 'vitest';
import { applyOps, emptyTimeline, makeMediaClip, type Timeline } from '@scarlet/timeline';
import { compareRange, compareVersions, needsChange } from './compare.js';
import { item } from './itemFixture.js';

/** A minute of one recording, and the same with its seconds 10 to 20 cut out. */
function cut(): { before: Timeline; after: Timeline } {
  const before = emptyTimeline('project');
  before.tracks[0]!.clips = [makeMediaClip('media', 0, 60, 0)];
  return { before, after: applyOps(before, [{ op: 'rippleDelete', start: 10, end: 20 }]) };
}

const change = { fromVersion: 'v1', toVersion: 'v2', appliedOnto: 'v1b' };

describe('compareVersions', () => {
  it('plays a waiting change on its own two versions', () => {
    expect(compareVersions(item({ itemType: 'pending_change' }), 'head', change)).toEqual({
      before: 'v1',
      after: 'v2',
    });
  });

  it('plays an applied edit against the head', () => {
    expect(compareVersions(item({}), 'head', change)).toEqual({ before: 'v1b', after: 'head' });
    expect(compareVersions(item({ beforeVersion: 'v0' }), 'head')).toEqual({
      before: 'v0',
      after: 'head',
    });
  });

  it('plays an open call from the footage it would cut', () => {
    const call = item({ itemType: 'staged_call', beforeVersion: 'v1' });
    expect(compareVersions(call, 'head', change)).toEqual({ before: 'v1', after: 'v2' });
  });

  it('has nothing to compare without a version before', () => {
    expect(compareVersions(item({}), 'head')).toBeNull();
  });

  it('knows when the change record must be read', () => {
    expect(needsChange(item({ beforeVersion: 'v0' }))).toBe(false);
    expect(needsChange(item({}))).toBe(true);
    expect(needsChange(item({ itemType: 'pending_change', beforeVersion: 'v0' }))).toBe(true);
  });
});

describe('compareRange', () => {
  const { before, after } = cut();

  it('plays the removed footage before and the join after, with lead-in and tail', () => {
    const edit = item({ removed: { start: 10, end: 20 }, at: 10, range: { start: 8, end: 13 } });
    expect(compareRange(edit, 'before', before, after)).toEqual({ start: 8, end: 23 });
    expect(compareRange(edit, 'after', before, after)).toEqual({ start: 8, end: 13 });
  });

  it('finds the same footage before an edit that names no removal', () => {
    const edit = item({ range: { start: 30, end: 32 } });
    expect(compareRange(edit, 'after', before, after)).toEqual({ start: 28, end: 35 });
    expect(compareRange(edit, 'before', before, after)).toEqual({ start: 38, end: 45 });
  });

  it('finds the join of an open call on the cut it would make', () => {
    const call = item({
      itemType: 'staged_call',
      range: undefined,
      removed: { start: 10, end: 20 },
    });
    expect(compareRange(call, 'before', before, after)).toEqual({ start: 8, end: 23 });
    expect(compareRange(call, 'after', before, after)).toEqual({ start: 8, end: 13 });
  });

  it("shows the old video's end for footage that was added since", () => {
    const short = emptyTimeline('project');
    short.tracks[0]!.clips = [makeMediaClip('media', 0, 10, 0)];
    const longer = applyOps(short, [
      { op: 'addClip', trackId: short.tracks[0]!.id, clip: makeMediaClip('outro', 0, 10, 10) },
    ]);
    const edit = item({ range: { start: 12, end: 14 } });
    expect(compareRange(edit, 'before', short, longer)).toEqual({ start: 8, end: 10 });
  });

  it('stays inside the video', () => {
    const edit = item({ range: { start: 49, end: 80 } });
    expect(compareRange(edit, 'after', before, after)).toEqual({ start: 47, end: 50 });
  });
});
