import { applyOps, type Project, type Timeline } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { SourceMonitorState } from '#lib/editor/source.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController, type ControllerEngine } from './controller.svelte';
import { FPS, asset, caption, media, timeline, track } from './testFixtures';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

const tl: Timeline = timeline([
  track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24)]),
  track('a1', 'audio', [media('s', 0, 10, 14)]),
]);

function setup() {
  const session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: 'v1',
      settings: { fps: FPS },
      media: [asset('m1', 100)],
    } as unknown as Project,
    timeline: tl,
    playhead: 2,
    selectedClipIds: [] as string[],
    range: null as { start: number; end: number } | null,
    refresh: vi.fn().mockResolvedValue(undefined),
    catchUp: vi.fn().mockResolvedValue(undefined),
    seek: vi.fn(),
    sourceMediaId: null as string | null,
    source: new SourceMonitorState(),
  };
  const engine = {
    proposeChangeSummary: vi.fn().mockResolvedValue({ change: { id: 'c', state: 'approved' } }),
    versions: vi.fn().mockResolvedValue({ versions: [] }),
    historyEdit: vi.fn(),
  };
  const controller = new TimelineController(
    withPlace(session) as unknown as EditorSession,
    engine as unknown as ControllerEngine
  );
  controller.pps = 100;
  controller.snapping = false;
  const saved = () => engine.proposeChangeSummary.mock.calls.at(-1)?.[1];
  return { controller, session, engine, saved };
}

beforeEach(() => vi.clearAllMocks());

describe('selection', () => {
  const linkedTl = timeline([
    track('v1', 'video', [media('a', 0, 10, 14, { link: 'L' }), media('b', 4, 20, 24)]),
    track('a1', 'audio', [media('s', 0, 10, 14, { link: 'L' })]),
  ]);

  it('takes the linked sound with its picture, unless asked for one clip', () => {
    const { controller, session } = setup();
    session.timeline = linkedTl;
    controller.select('a');
    expect(session.selectedClipIds.sort()).toEqual(['a', 's']);
    controller.select('a', { alone: true });
    expect(session.selectedClipIds).toEqual(['a']);
  });

  it('adds and removes with the additive modifier', () => {
    const { controller, session } = setup();
    session.timeline = linkedTl;
    controller.select('b');
    controller.select('a', { additive: true });
    expect(session.selectedClipIds.sort()).toEqual(['a', 'b', 's']);
    controller.select('a', { additive: true });
    expect(session.selectedClipIds).toEqual(['b']);
  });

  it('selects only the clip clicked once its picture and sound are unlinked, though still in sync', async () => {
    const { controller, session, saved } = setup();
    session.timeline = linkedTl;
    controller.select('a');
    await controller.run('toggleLink');
    expect(saved().description).toBe('Unlink clips');
    session.timeline = applyOps(linkedTl, saved().ops);
    controller.select('a');
    expect(session.selectedClipIds).toEqual(['a']);
    controller.select('s');
    expect(session.selectedClipIds).toEqual(['s']);
  });

  it('selects one clip at a time with linked selection off', () => {
    const { controller, session } = setup();
    session.timeline = linkedTl;
    controller.linking = false;
    controller.select('a');
    expect(session.selectedClipIds).toEqual(['a']);
  });
});

describe('commands', () => {
  it('saves a blade cut on the version shown and reads the result back', async () => {
    const { controller, session, engine, saved } = setup();
    await controller.run('blade');
    expect(engine.proposeChangeSummary).toHaveBeenCalledTimes(1);
    expect(saved()).toMatchObject({ fromVersion: 'v1', autoApprove: true });
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(['splitClip', 'splitClip']);
    expect(session.refresh).toHaveBeenCalled();
    expect(controller.busy).toBe(false);
    expect(controller.preview).toBeNull();
  });

  it('marks in and out at the playhead', async () => {
    const { controller, session } = setup();
    await controller.run('markIn');
    expect(session.range).toEqual({ start: 2, end: 8 });
    session.playhead = 3;
    await controller.run('markOut');
    expect(session.range).toEqual({ start: 2, end: 3 });
    await controller.run('clearRange');
    expect(session.range).toBeNull();
  });

  it('closes a selected gap on its track only', async () => {
    const { controller, saved } = setup();
    controller.selectGap('v1', { start: 1, end: 2 });
    await controller.run('lift');
    expect(saved().ops).toEqual([{ op: 'rippleDelete', start: 1, end: 2, trackIds: ['v1'] }]);
  });

  it('says what the engine refused and keeps working', async () => {
    const { controller, engine } = setup();
    engine.proposeChangeSummary.mockRejectedValue(new Error('no such clip'));
    controller.select('b');
    await controller.run('lift');
    expect(toast.error).toHaveBeenCalledWith('no such clip');
    expect(controller.busy).toBe(false);
  });

  it('builds a second press on the first: the clip is gone, so nothing is left to delete', async () => {
    const { controller, engine } = setup();
    controller.select('b');
    await Promise.all([controller.run('lift'), controller.run('lift')]);
    expect(engine.proposeChangeSummary).toHaveBeenCalledTimes(1);
  });
});

describe('dragging', () => {
  it('previews while the pointer moves and saves where it is let go', async () => {
    const { controller, saved } = setup();
    controller.startDrag('b', 'body', 500, 'v1');
    controller.moveDrag(700, 'v1');
    expect(controller.shown?.tracks[0].clips[1].timelineIn).toBe(6);
    await controller.endDrag();
    expect(saved().ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 6 }]);
  });

  it('treats a press without movement as a click', async () => {
    const { controller, engine } = setup();
    controller.startDrag('b', 'body', 500, 'v1');
    controller.moveDrag(501, 'v1');
    await controller.endDrag();
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });

  it('makes the track a clip is dropped on, once', async () => {
    const { controller, saved } = setup();
    controller.startDrag('b', 'body', 500, 'v1');
    controller.moveDrag(600, 'new:video:2');
    controller.moveDrag(700, 'new:video:2');
    await controller.endDrag();
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(['addTrack', 'moveClip']);
  });

  it('only moves in time over a lane of another kind', async () => {
    const { controller, saved } = setup();
    controller.startDrag('b', 'body', 500, 'v1');
    controller.moveDrag(600, 'a1');
    await controller.endDrag();
    expect(saved().ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 5 }]);
  });

  it('saves nothing when cancelled', async () => {
    const { controller, engine } = setup();
    controller.startDrag('b', 'body', 500, 'v1');
    controller.moveDrag(700, 'v1');
    await controller.run('cancel');
    await controller.endDrag();
    expect(controller.preview).toBeNull();
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });
});

describe('a drag while the zoom changes', () => {
  it('keeps the clip under the pointer', async () => {
    const { controller, saved } = setup();
    // Pressed at 5 s, and still at 5 s of the timeline once zoomed in twice.
    controller.startDrag('b', 'body', 500, 'v1');
    controller.pps = 200;
    controller.moveDrag(1200, 'v1');
    await controller.endDrag();
    expect(saved().ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 5 }]);
  });
});

describe('importSrt', () => {
  it('adds the cues as captions', async () => {
    const { controller, saved } = setup();
    await controller.importSrt(new File(['1\n00:00:01,000 --> 00:00:02,000\nhi'], 'a.srt'));
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(['addTrack', 'addClip']);
  });

  const srt = (...blocks: string[]) => new File([blocks.join('\n\n')], 'a.srt');
  const HI = '1\n00:00:01,000 --> 00:00:02,000\nhi';
  const captioned = timeline([
    track('v1', 'video', [media('a', 0, 10, 14)]),
    track('c1', 'caption', [caption('old', 0, 1)]),
  ]);

  it('says how many blocks it could not read', async () => {
    const { controller, saved } = setup();
    await controller.importSrt(srt(HI, 'no time\nhere', '3\n00:00:04,000 --> 00:00:03,000\nback'));
    expect(saved().ops).toHaveLength(2);
    expect(toast.info).toHaveBeenCalledWith(
      'Imported 1 caption. 2 blocks were skipped: no times, no text, an end before its start, or past the first 5,000.'
    );
  });

  it.each([
    [true, ['removeClip', 'addClip'], 'Replace captions'],
    [false, ['addClip'], 'Import captions'],
  ])('asks before a second set of captions: replace %s', async (replace, ops, said) => {
    const { controller, session, engine, saved } = setup();
    session.timeline = captioned;
    await controller.importSrt(srt(HI));
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(controller.captionImport).toMatchObject({ existing: 1, cues: [{ text: 'hi' }] });
    await controller.finishCaptionImport(replace);
    expect(controller.captionImport).toBeNull();
    expect(saved()).toMatchObject({ description: said });
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(ops);
  });

  it('says when a file holds no captions', async () => {
    const { controller, engine } = setup();
    await controller.importSrt(new File(['not captions'], 'a.srt'));
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalled();
  });
});

describe('placing by hand', () => {
  const placed = (ops: { op: string; clip?: { mediaId?: string; timelineIn?: number } }[]) =>
    ops.find((o) => o.op === 'overwriteClip' || o.op === 'insertClip')?.clip;

  it('overwrites the source marks at the playhead and moves the playhead after the clip', async () => {
    const { controller, session, saved } = setup();
    session.sourceMediaId = 'm1';
    session.source.time = 30;
    session.source.markIn('m1');
    session.source.time = 31.5;
    session.source.markOut('m1');
    controller.run('overwrite');
    await vi.waitFor(() => expect(saved()).toBeDefined());
    expect(saved().description).toBe('Overwrite with m1.mp4');
    expect(placed(saved().ops)).toMatchObject({ mediaId: 'm1', timelineIn: 2, sourceIn: 30 });
    await vi.waitFor(() => expect(session.seek).toHaveBeenCalledWith(3.5));
  });

  it('marks the source, not the timeline, while the source monitor is open', async () => {
    const { controller, session } = setup();
    session.sourceMediaId = 'm1';
    session.source.time = 7;
    await controller.run('markIn');
    expect(session.source.marksOf('m1')).toEqual({ in: 7 });
    expect(session.range).toBeNull();
  });

  it('says what to do when nothing is open in the source monitor', async () => {
    const { controller, engine } = setup();
    await controller.run('insert');
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith('Open a file in the source monitor first.');
  });

  it('appends after the last clip of the track', async () => {
    const { controller, session, saved } = setup();
    session.sourceMediaId = 'm1';
    await controller.run('append');
    await vi.waitFor(() => expect(saved()).toBeDefined());
    expect(placed(saved().ops)).toMatchObject({ timelineIn: 8 });
  });

  it('drops a file from the bin onto a lane at the pointer, and refuses a lane of the wrong kind', async () => {
    const { controller, saved, engine } = setup();
    controller.beginMediaDrag('m1');
    expect(controller.hoverMediaDrop('a1', 300)).toBe(false);
    expect(controller.hoverMediaDrop('v1', 300)).toBe(true);
    expect(controller.dropGhost).toEqual({ laneId: 'v1', start: 3, end: 103 });
    await controller.dropMedia('a1', 300, false);
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    controller.beginMediaDrag('m1');
    await controller.dropMedia('v1', 300, false);
    await vi.waitFor(() => expect(saved()).toBeDefined());
    expect(saved().description).toBe('Overwrite with m1.mp4');
    expect(placed(saved().ops)).toMatchObject({ timelineIn: 3 });
    expect(controller.dropGhost).toBeNull();
  });
});

describe('placing with the sound apart', () => {
  it('lays the picture silent and its sound on an audio track free there, linked', async () => {
    const { controller, session, saved } = setup();
    controller.soundApart = true;
    session.sourceMediaId = 'm1';
    await controller.run('append');
    await vi.waitFor(() => expect(saved()).toBeDefined());
    const lay = saved().ops.filter((o: { op: string }) => o.op === 'overwriteClip');
    expect(lay.map((o: { trackId: string }) => o.trackId)).toEqual(['v1', 'a1']);
    expect(lay[0].clip.volume).toBe(0);
    expect(lay[1].clip.link).toBe(lay[0].clip.link);
  });

  const shots = timeline([
    track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24), media('c', 8, 30, 34)]),
    track('a1', 'audio', [media('x', 0, 10, 14), media('y', 4, 20, 24), media('z', 8, 30, 34)]),
  ]);
  const soundTrack = (ops: { op: string; trackId?: string }[]) =>
    ops.find((o) => o.op === 'overwriteClip')?.trackId;

  it('inserts at a cut with the sound on the track whose later clips it moves right', async () => {
    const { controller, session, saved } = setup();
    session.timeline = shots;
    controller.soundApart = true;
    session.sourceMediaId = 'm1';
    session.playhead = 4;
    await controller.run('insert');
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(['insertClip', 'overwriteClip']);
    expect(soundTrack(saved().ops)).toBe('a1');
    const a1 = applyOps(shots, saved().ops).tracks[1];
    expect(a1.clips.map((c) => c.timelineIn)).toEqual([0, 4, 104, 108]);
  });

  it('gives the sound a new track when a clip plays across the insert, or an overwrite covers one', async () => {
    const { controller, session, saved } = setup();
    session.timeline = shots;
    controller.soundApart = true;
    session.sourceMediaId = 'm1';
    session.playhead = 6;
    await controller.run('insert');
    expect(saved().ops[0]).toMatchObject({ op: 'addTrack', track: { name: 'A2' } });
    session.playhead = 4;
    await controller.run('overwrite');
    expect(saved().ops[0]).toMatchObject({ op: 'addTrack', track: { kind: 'audio' } });
  });

  it('chooses the sound track of a drop by whether it inserts', async () => {
    const { controller, session, saved } = setup();
    session.timeline = shots;
    controller.soundApart = true;
    controller.beginMediaDrag('m1');
    await controller.dropMedia('v1', 400, true);
    expect(saved().ops.map((o: { op: string }) => o.op)).toEqual(['insertClip', 'overwriteClip']);
    expect(soundTrack(saved().ops)).toBe('a1');
  });
});

describe('a click while a save runs', () => {
  it('keeps the pending edit on screen when no drag was under way', async () => {
    const { controller, engine } = setup();
    let answer: (value: unknown) => void = () => {};
    engine.proposeChangeSummary.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const saving = controller.commit([{ op: 'removeClip', clipId: 'b' }], 'Delete clips');
    const shown = () => controller.shown?.tracks[0].clips.map((c) => c.id);
    expect(shown()).toEqual(['a']);
    await controller.endDrag();
    controller.cancelDrag();
    expect(shown()).toEqual(['a']);
    answer({ change: { id: 'c' } });
    await saving;
  });
});

describe('tools, tracks and links', () => {
  it('picks the drag tool from its key', async () => {
    const { controller } = setup();
    await controller.run('toolRipple');
    expect(controller.tool).toBe('ripple');
    await controller.run('toolSlide');
    expect(controller.tool).toBe('slide');
    await controller.run('toolSelect');
    expect(controller.tool).toBe('select');
  });

  it('ripple-trims the selected clip to the playhead', async () => {
    const { controller, session, saved } = setup();
    controller.select('b', { alone: true });
    session.playhead = 5;
    await controller.run('rippleTrimHead');
    expect(saved().ops).toEqual([
      { op: 'rippleTrim', clipId: 'b', edge: 'head', delta: 1, trackIds: ['v1', 'a1'] },
    ]);
  });

  it('will not drag a clip on a locked track, and says why', async () => {
    const { controller, session, engine } = setup();
    session.timeline = timeline([
      { ...track('v1', 'video', [media('a', 0, 10, 14)]), locked: true },
    ]);
    controller.startDrag('a', 'body', 500, 'v1');
    controller.moveDrag(700, 'v1');
    await controller.endDrag();
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(toast.info).toHaveBeenCalledWith('v1 is locked: unlock it to edit its clips.');
  });

  it("shows the engine's refusal when an edit would reach a locked track anyway", async () => {
    const { controller, session, engine } = setup();
    session.timeline = timeline([
      track('v1', 'video', [media('p', 0, 10, 14, { link: 'L' })]),
      { ...track('a1', 'audio', [media('s', 0, 10, 14, { link: 'L' })]), locked: true },
    ]);
    controller.startDrag('p', 'body', 500, 'v1');
    controller.moveDrag(700, 'v1');
    expect(controller.preview).toBeNull();
    await controller.endDrag();
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith('a1 is locked: unlock it to edit its clips.');
  });

  it('locks, solos and sets the level and pan of a track', async () => {
    const { controller, saved } = setup();
    const v1 = tl.tracks[0];
    await controller.toggleTrack(v1, 'locked');
    expect(saved()).toMatchObject({
      description: 'Lock v1',
      ops: [{ op: 'updateTrack', trackId: 'v1', patch: { locked: true } }],
    });
    await controller.toggleTrack(v1, 'solo');
    expect(saved().ops[0].patch).toEqual({ solo: true });
    await controller.mixTrack(v1, { volume: 0.5 });
    expect(saved()).toMatchObject({
      description: 'Set the level of v1 to -6.0 dB',
      ops: [{ op: 'updateTrack', trackId: 'v1', patch: { volume: 0.5 } }],
    });
    await controller.mixTrack(v1, { pan: -0.25 });
    expect(saved()).toMatchObject({ description: 'Pan v1 L25' });
  });

  it('links the selection with Ctrl+L and selects both sides of a link', async () => {
    const { controller, session, saved } = setup();
    session.selectedClipIds = ['b', 's'];
    await controller.run('toggleLink');
    expect(saved().description).toBe('Link clips');
    expect(saved().ops.map((o: { patch: { link: string } }) => o.patch.link)).toHaveLength(2);
  });
});

describe('markers from the keyboard', () => {
  const flagged = (...times: number[]) => ({
    ...tl,
    markers: times.map((time, i) => ({
      id: `mk_${i}`,
      time,
      kind: 'note' as const,
      text: '',
      resolved: false,
    })),
  });

  it('adds a note at the playhead, on a whole frame', async () => {
    const { controller, session, saved } = setup();
    session.playhead = 2.01;
    await controller.run('addMarker');
    expect(saved().ops).toMatchObject([
      { op: 'addMarker', marker: { time: 2, kind: 'note', text: '' } },
    ]);
    expect(controller.markersOpen).toBe(false);
  });

  it('opens the list instead of stacking a second marker on one frame', async () => {
    const { controller, session, engine } = setup();
    session.timeline = flagged(2);
    await controller.run('addMarker');
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(controller.markersOpen).toBe(true);
  });

  it('goes to the next and the previous marker, past the one under the playhead', async () => {
    const { controller, session } = setup();
    session.timeline = flagged(5, 2, 1);
    await controller.run('nextMarker');
    expect(session.seek).toHaveBeenLastCalledWith(5);
    await controller.run('previousMarker');
    expect(session.seek).toHaveBeenLastCalledWith(1);
  });

  it('says so when there is no marker that way', async () => {
    const { controller, session } = setup();
    session.timeline = flagged(1);
    await controller.run('nextMarker');
    expect(toast.info).toHaveBeenCalledWith('No marker after the playhead.');
    session.timeline = flagged(3);
    await controller.run('previousMarker');
    expect(toast.info).toHaveBeenCalledWith('No marker before the playhead.');
    expect(session.seek).not.toHaveBeenCalled();
  });

  it('brings a marker out of view into the middle of the view', async () => {
    const { controller, session } = setup();
    session.timeline = flagged(30);
    controller.viewWidth = 800;
    await controller.run('nextMarker');
    expect(controller.scrollLeft).toBe(30 * 100 - 400);
  });

  it('snaps a dragged clip to a marker', () => {
    const { controller, session } = setup();
    session.timeline = flagged(9);
    controller.snapping = true;
    controller.startDrag('b', 'body', 0, 'v1');
    // 4 s + 4.96 s is within 8 pixels of the marker at 9 s.
    controller.moveDrag(496, 'v1');
    expect(controller.snapLine).toBe(9);
  });
});

describe('moving the playhead by clicking the timeline', () => {
  it('puts the playhead on the frame at a point of the timeline, inside the cut', () => {
    const { controller, session } = setup();
    controller.seekToX(456);
    expect(session.seek).toHaveBeenLastCalledWith(137 / FPS);
    controller.seekToX(-50);
    expect(session.seek).toHaveBeenLastCalledWith(0);
    controller.seekToX(100_000);
    expect(session.seek).toHaveBeenLastCalledWith(controller.duration);
  });
});

describe('pictures and waveforms while zooming', () => {
  it('keep the zoom they were fetched at until the zoom stops, then follow it', () => {
    vi.useFakeTimers();
    try {
      const { controller } = setup();
      expect(controller.picturePps).toBe(100);
      controller.zoom(1.5);
      controller.zoom(1.5);
      vi.advanceTimersByTime(100);
      controller.zoom(1.5);
      expect(controller.picturePps).toBe(100);
      vi.advanceTimersByTime(300);
      expect(controller.picturePps).toBeCloseTo(337.5);
    } finally {
      vi.useRealTimers();
    }
  });
});

/** The same cut with `a` and its sound linked, as Ctrl+L stores it. */
const linkedCut: Timeline = timeline([
  track('v1', 'video', [media('a', 0, 10, 14, { link: 'l1' }), media('b', 4, 20, 24)]),
  track('a1', 'audio', [media('s', 0, 10, 14, { link: 'l1' })]),
]);

function setupLinked() {
  const set = setup();
  set.session.timeline = linkedCut;
  return set;
}

describe('the blade tool', () => {
  it('is picked by its command, and cuts the clip clicked, with its sound, at the point clicked', async () => {
    const { controller, saved } = setupLinked();
    await controller.run('toolBlade');
    expect(controller.tool).toBe('blade');
    await controller.bladeAt('a', 150);
    // The engine splits the linked sound along with the picture named.
    expect(saved().ops).toMatchObject([{ op: 'splitClip', clipId: 'a', at: 1.5 }]);
  });

  it('cuts only the side clicked with Alt held, leaving the other linked', async () => {
    const { controller, saved } = setupLinked();
    await controller.bladeAt('a', 150, true);
    expect(saved().ops).toMatchObject([
      { op: 'updateClip', clipId: 's', patch: { link: null } },
      { op: 'splitClip', clipId: 'a', at: 1.5 },
      { op: 'updateClip', clipId: 's', patch: { link: 'l1' } },
    ]);
  });

  it('snaps the cut to the playhead when snapping is on', async () => {
    const { controller, saved } = setup();
    controller.snapping = true;
    await controller.bladeAt('a', 205);
    expect(saved().ops[0]).toMatchObject({ clipId: 'a', at: 2 });
  });

  it('cuts nothing when clicked on the clip’s own edge, and not the tracks around it', async () => {
    const { controller, engine } = setup();
    await controller.bladeAt('b', 400);
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });
});

describe('moving between edits', () => {
  it('goes to the previous and next edit point', async () => {
    const { controller, session } = setup();
    await controller.run('nextEdit');
    expect(session.seek).toHaveBeenLastCalledWith(4);
    await controller.run('previousEdit');
    expect(session.seek).toHaveBeenLastCalledWith(0);
  });

  it('fits the whole cut in the view', async () => {
    const { controller } = setup();
    controller.viewWidth = 824;
    controller.scrollLeft = 300;
    await controller.run('fit');
    expect([controller.pps, controller.scrollLeft]).toEqual([100, 0]);
    controller.viewWidth = 424;
    await controller.run('fit');
    expect(controller.pps).toBe(50);
  });

  it('turns skimming on and off', async () => {
    const { controller } = setup();
    expect(controller.skimming).toBe(false);
    await controller.run('toggleSkim');
    expect(controller.skimming).toBe(true);
    await controller.run('toggleSkim');
    expect(controller.skimming).toBe(false);
  });

  it('moves the playhead to a typed timecode, inside the cut', async () => {
    const { controller, session } = setup();
    await controller.run('goToTimecode');
    expect(controller.timecodeOpen).toBe(true);
    expect(controller.goToTimecode('+10')).toBe(true);
    expect(session.seek).toHaveBeenLastCalledWith((2 * FPS + 10) / FPS);
    expect(controller.goToTimecode('1:00:00')).toBe(true);
    expect(session.seek).toHaveBeenLastCalledWith(8);
    expect(controller.goToTimecode('soon')).toBe(false);
    expect(toast.error).toHaveBeenCalled();
  });
});

describe('marking a clip and match frame', () => {
  it('marks the range of the clip under the playhead', async () => {
    const { controller, session } = setup();
    session.playhead = 5;
    await controller.run('markClip');
    expect(session.range).toEqual({ start: 4, end: 8 });
  });

  it('marks the whole file while the source monitor has the keys', async () => {
    const { controller, session } = setup();
    session.sourceMediaId = 'm1';
    await controller.run('markClip');
    expect(session.source.marksOf('m1')).toEqual({ in: 0, out: 100 });
    expect(session.range).toBeNull();
  });

  it('marks the timeline when the source is beside the programme and the focus is not on it', async () => {
    const { controller, session } = setup();
    Object.assign(session, { sourceMediaId: 'm1', sideBySide: true, sourceFocused: false });
    await controller.run('markIn');
    expect(session.range).toEqual({ start: 2, end: 8 });
    expect(session.source.marksOf('m1')).toEqual({});
  });

  it('opens the source of the clip under the playhead at the same frame', async () => {
    const { controller, session } = setup();
    await controller.run('matchFrame');
    expect(session.sourceMediaId).toBe('m1');
    const shown = vi.fn();
    session.source.onSeek(shown);
    // Clip `a` plays its file from 10 s; the playhead is 2 s into it.
    expect(shown).toHaveBeenCalledWith(12);
  });

  it('seeks the source monitor already showing that file', async () => {
    const { controller, session } = setup();
    const shown = vi.fn();
    session.sourceMediaId = 'm1';
    session.source.onSeek(shown);
    session.playhead = 5;
    await controller.run('matchFrame');
    expect(shown).toHaveBeenLastCalledWith(21);
  });

  it('says when there is no source under the playhead', async () => {
    const { controller, session } = setup();
    session.playhead = 20;
    await controller.run('matchFrame');
    expect(session.sourceMediaId).toBeNull();
    expect(toast.info).toHaveBeenCalled();
  });
});

describe('selecting with a box', () => {
  it('takes the clips it covers with their linked sound, on top of what was kept', () => {
    const { controller, session } = setupLinked();
    controller.selectBox(['v1'], 1, 2);
    expect(session.selectedClipIds.sort()).toEqual(['a', 's']);
    controller.selectBox(['v1'], 5, 6, ['s']);
    expect(session.selectedClipIds.sort()).toEqual(['b', 's']);
  });
});

describe('reading the save back', () => {
  it('waits for the version the save made instead of reading the whole workspace again', async () => {
    const { controller, session, engine } = setup();
    engine.proposeChangeSummary.mockResolvedValue({
      change: { id: 'c', state: 'approved', toVersion: 'v2' },
    });
    session.selectedClipIds = ['a'];
    await controller.run('blade');
    expect(session.catchUp).toHaveBeenCalledWith('v2');
    expect(session.refresh).not.toHaveBeenCalled();
  });

  it('reads the workspace again after a refusal, to show what is saved', async () => {
    const { controller, session, engine } = setup();
    engine.proposeChangeSummary.mockRejectedValue(new Error('no'));
    session.selectedClipIds = ['a'];
    await controller.run('blade');
    expect(session.refresh).toHaveBeenCalled();
    expect(session.catchUp).not.toHaveBeenCalled();
  });
});
