import { applyOps, clipEnd, type Timeline, type TimelineOp } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { captionImportOps, moveOps, removeOps, rippleDeleteOps, splitOps } from './edits';
import { FPS, caption, media, timeline, track } from './testFixtures';

function after(tl: Timeline, ops: TimelineOp[]): [string, number, number][][] {
  return applyOps(tl, ops).tracks.map((t) =>
    t.clips.map((c) => [c.id, c.timelineIn, clipEnd(c)] as [string, number, number])
  );
}

const tl = timeline([
  track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 0, 4)]),
  track('a1', 'audio', [media('s', 0, 0, 8, { mediaId: 'music' })]),
]);

describe('splitOps', () => {
  it('splits linked clips once: the engine splits the partner along with the clip named', () => {
    const linked = timeline([
      track('v1', 'video', [media('a', 0, 10, 14, { link: 'l1' })]),
      track('a1', 'audio', [media('s', 0, 10, 14, { link: 'l1' })]),
    ]);
    for (const selected of [['a', 's'], []]) {
      const ops = splitOps(linked, selected, 2, FPS);
      expect(ops.map((o) => (o.op === 'splitClip' ? o.clipId : o.op))).toEqual(['a']);
      expect(applyOps(linked, ops).tracks.map((t) => t.clips.length)).toEqual([2, 2]);
    }
  });

  it('splits every clip under the playhead when none of the selected ones is there', () => {
    const ops = splitOps(tl, ['b'], 2, FPS);
    expect(ops.map((o) => (o.op === 'splitClip' ? [o.clipId, o.at] : o.op))).toEqual([
      ['a', 2],
      ['s', 2],
    ]);
  });

  it('splits only the selected clips under the playhead', () => {
    expect(splitOps(tl, ['a'], 2, FPS)).toHaveLength(1);
  });

  it('leaves a locked track whole when no selected clip is under the playhead', () => {
    const held = timeline([tl.tracks[0], { ...tl.tracks[1], locked: true }]);
    expect(splitOps(held, [], 2, FPS).map((o) => (o.op === 'splitClip' ? o.clipId : ''))).toEqual([
      'a',
    ]);
  });

  it('does not split at a clip edge', () => {
    expect(splitOps(tl, ['a'], 4, FPS).map((o) => (o.op === 'splitClip' ? o.clipId : ''))).toEqual([
      's',
    ]);
  });
});

describe('removeOps and rippleDeleteOps', () => {
  it('lifts the selected clips and leaves the gap', () => {
    expect(after(tl, removeOps(tl, ['a']))[0]).toEqual([['b', 4, 8]]);
  });

  it("closes the selected clip's stretch on its own track and leaves a music bed across it whole", () => {
    const [video, audio] = after(tl, rippleDeleteOps(tl, ['a'], null));
    expect(video).toEqual([['b', 0, 4]]);
    expect(audio).toEqual([['s', 0, 8]]);
  });

  it('ripple deletes one B-roll clip without touching the A-roll and sound under it', () => {
    const layered = timeline([
      track('v1', 'video', [media('aroll', 0, 0, 10)]),
      track('v2', 'video', [media('broll', 2, 0, 2), media('later', 6, 0, 1)]),
      track('a1', 'audio', [media('talk', 0, 0, 10)]),
    ]);
    expect(after(layered, rippleDeleteOps(layered, ['broll'], null))).toEqual([
      [['aroll', 0, 10]],
      [['later', 4, 5]],
      [['talk', 0, 10]],
    ]);
  });

  it('closes up a track with nothing across the stretch, and the linked sound with its picture', () => {
    const linked = timeline([
      track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 0, 4)]),
      track('a1', 'audio', [media('a-sound', 0, 0, 4), media('b-sound', 4, 0, 4)]),
      track('v2', 'video', [caption('late title', 5, 6)]),
    ]);
    expect(after(linked, rippleDeleteOps(linked, ['a', 'a-sound'], null))).toEqual([
      [['b', 0, 4]],
      [['b-sound', 0, 4]],
      [['late title', 1, 2]],
    ]);
  });

  it('removes the marked range from every track when nothing is selected', () => {
    expect(rippleDeleteOps(tl, [], { start: 1, end: 2 })).toEqual([
      { op: 'rippleDelete', start: 1, end: 2 },
    ]);
    expect(rippleDeleteOps(tl, [], null)).toEqual([]);
    // Clips selected and since gone are not "none selected".
    expect(rippleDeleteOps(tl, ['gone'], { start: 1, end: 2 })).toEqual([]);
  });

  it('closes the marked range up on every track but a locked one', () => {
    const held = timeline([tl.tracks[0], { ...tl.tracks[1], locked: true }]);
    expect(rippleDeleteOps(held, [], { start: 1, end: 2 })).toEqual([
      { op: 'rippleDelete', start: 1, end: 2, trackIds: ['v1'] },
    ]);
  });

  it('orders separate stretches last first, so earlier times stay true', () => {
    const three = timeline([
      track('v1', 'video', [media('a', 0, 0, 1), media('b', 1, 0, 1), media('c', 2, 0, 1)]),
    ]);
    expect(after(three, rippleDeleteOps(three, ['a', 'c'], null))[0]).toEqual([['b', 0, 1]]);
  });
});

describe('moveOps', () => {
  it('moves every clip of the selection by the same amount, not before zero', () => {
    const late = timeline([
      track('v1', 'video', [media('a', 2, 0, 1)]),
      track('a1', 'audio', [media('s', 5, 0, 1)]),
    ]);
    expect(after(late, moveOps(late, ['a', 's'], 'a', -100, null))).toEqual([
      [['a', 0, 1]],
      [['s', 3, 4]],
    ]);
  });

  it('overwrites what a moved clip lands on', () => {
    expect(after(tl, moveOps(tl, ['b'], 'b', -2, null))[0]).toEqual([
      ['a', 0, 2],
      ['b', 2, 6],
    ]);
  });

  it('lets two moved clips land on the same clip', () => {
    const long = timeline([
      track('v1', 'video', [media('a', 0, 0, 1), media('b', 3, 0, 1), media('c', 5, 0, 10)]),
    ]);
    const rows = after(long, moveOps(long, ['a', 'b'], 'a', 6, null))[0];
    expect(rows.map(([, start, end]) => [start, end])).toEqual([
      [5, 6],
      [6, 7],
      [7, 9],
      [9, 10],
      [10, 15],
    ]);
  });

  it('moves the dragged clip to an existing track', () => {
    const two = timeline([track('v1', 'video', [media('a', 0, 0, 4)]), track('v2', 'video')]);
    expect(after(two, moveOps(two, ['a'], 'a', 1, { trackId: 'v2' }))).toEqual([[], [['a', 1, 5]]]);
  });

  it('creates the track it is dropped on', () => {
    const fresh = track('v9', 'video');
    const out = applyOps(tl, moveOps(tl, ['b'], 'b', 0, { create: fresh }));
    expect(out.tracks.map((t) => t.id)).toEqual(['v1', 'a1', 'v9']);
    expect(out.tracks[2].clips.map((c) => c.id)).toEqual(['b']);
  });

  it('keeps a clip off a track of another kind', () => {
    expect(moveOps(tl, ['b'], 'b', 0, { trackId: 'a1' })).toEqual([]);
  });

  it('does nothing when nothing moves', () => {
    expect(moveOps(tl, ['b'], 'b', 0, null)).toEqual([]);
  });
});

describe('captionImportOps', () => {
  const cues = [{ start: 1, end: 2, text: 'hi' }];

  it('adds a caption track first when there is none', () => {
    const out = applyOps(tl, captionImportOps(tl, cues));
    const captions = out.tracks.find((t) => t.kind === 'caption');
    expect(captions?.clips.map((c) => [c.timelineIn, clipEnd(c)])).toEqual([[1, 2]]);
  });

  it('uses the caption track there is', () => {
    const with_ = timeline([track('c1', 'caption', [caption('c', 5, 6)])]);
    expect(captionImportOps(with_, cues).map((o) => o.op)).toEqual(['addClip']);
  });

  it('adds nothing for no cues', () => {
    expect(captionImportOps(tl, [])).toEqual([]);
  });

  it('replaces the captions there are when asked to', () => {
    const cues = [{ start: 5, end: 6, text: 'new' }];
    const old = timeline([track('c1', 'caption', [caption('x', 0, 1), caption('y', 2, 3)])]);
    const [captions] = applyOps(old, captionImportOps(old, cues, true)).tracks;
    expect(captions.clips.map((c) => c.kind === 'caption' && c.text)).toEqual(['new']);
  });
});
