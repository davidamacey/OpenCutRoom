// Edits made faster than the engine saves them: each lands, in order, as its own undo step, or the user is told.
import { applyOps, type Project, type Timeline, type TimelineOp } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { SourceMonitorState } from '#lib/editor/source.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController, type ControllerEngine } from './controller.svelte';
import { HAND_EDIT } from './handEdit';
import { FPS, asset, media, timeline, track } from './testFixtures';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

interface Stored {
  version: string;
  parent: string | null;
  revertsVersion?: string;
  changeId?: string;
  timeline: Timeline;
}

/**
 * An engine that keeps versions as Scarlet's does: a save must name the head it was made on, every save and every
 * revert is a version, and a revert brings back what was there before the reverted version. Saves wait while `hold`
 * is set, as a slow save does.
 */
function fakeEngine(first: Timeline) {
  const versions: Stored[] = [{ version: 'v1', parent: null, timeline: first }];
  let head = versions[0];
  let gate: Promise<void> = Promise.resolve();
  let open = () => {};
  const add = (entry: Omit<Stored, 'version'>) => {
    const version = `v${versions.length + 1}`;
    const stored = { ...entry, version, timeline: { ...entry.timeline, version } };
    versions.push(stored);
    head = stored;
  };
  const engine = {
    proposeChangeSummary: vi.fn(
      async (_: string, body: { fromVersion: string; ops: TimelineOp[]; description: string }) => {
        await gate;
        if (body.fromVersion !== head.version) throw new Error('made on an old version');
        const changeId = `c${versions.length + 1}`;
        add({ parent: head.version, changeId, timeline: applyOps(head.timeline, body.ops) });
        return { change: { id: changeId, toVersion: head.version } };
      }
    ),
    versions: vi.fn(async () => ({ versions: versions.map(({ timeline: _, ...v }) => v) })),
    changeRecord: vi.fn(async (id: string) => ({
      change: { id, reason: HAND_EDIT, author: { type: 'human' }, ops: [{ op: 'moveClip' }] },
    })),
    historyEdit: vi.fn(async (_: string, target: string, __: string, from: string) => {
      if (from !== head.version) throw new Error('made on an old version');
      const reverted = versions.find((v) => v.version === target)!;
      const before = versions.find((v) => v.version === reverted.parent)!;
      add({ parent: head.version, revertsVersion: target, timeline: before.timeline });
      return {};
    }),
  };
  return {
    engine,
    head: () => head,
    hold: () => (gate = new Promise((resolve) => (open = resolve))),
    release: () => open(),
  };
}

const start: Timeline = timeline([
  track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 28)]),
  track('a1', 'audio', [media('s', 0, 10, 14)]),
]);

function setup() {
  const fake = fakeEngine(start);
  const session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: 'v1',
      branch: 'main',
      settings: { fps: FPS },
      media: [asset('m1', 100)],
    } as unknown as Project,
    timeline: start as Timeline | null,
    playhead: 0,
    selectedClipIds: [] as string[],
    range: null,
    refresh: vi.fn(async () => {
      session.timeline = fake.head().timeline;
      session.project = { ...session.project, head: fake.head().version } as Project;
    }),
    // As the session does: read only when the version is not shown yet.
    catchUp: vi.fn(async (version: string) => {
      if (session.timeline?.version !== version) await session.refresh();
    }),
    seek: vi.fn(),
    sourceMediaId: null,
    source: new SourceMonitorState(),
  };
  const controller = new TimelineController(
    session as unknown as EditorSession,
    fake.engine as unknown as ControllerEngine
  );
  controller.pps = 100;
  controller.snapping = false;
  const sent = () =>
    fake.engine.proposeChangeSummary.mock.calls.map(([, body]) => ({
      from: body.fromVersion,
      what: body.description,
    }));
  return { controller, session, fake, sent };
}

const clipsOf = (tl: Timeline | null, trackId: string) =>
  tl!.tracks
    .find((t) => t.id === trackId)!
    .clips.map((c) => [
      c.timelineIn,
      c.timelineIn + (c.kind === 'media' ? c.sourceOut - c.sourceIn : 0),
    ]);

/** Split, split, move and trim, all while the first split is still saving. */
function editFast({ controller, session }: ReturnType<typeof setup>): Promise<unknown>[] {
  const runs: Promise<unknown>[] = [];
  session.selectedClipIds = ['b'];
  session.playhead = 5;
  runs.push(controller.run('blade'));
  session.playhead = 6;
  runs.push(controller.run('blade'));
  controller.startDrag('s', 'body', 0, 'a1', { alone: true });
  controller.moveDrag(1000, 'a1');
  runs.push(controller.endDrag());
  session.playhead = 12;
  runs.push(controller.run('trimTail'));
  return runs;
}

beforeEach(() => vi.clearAllMocks());

describe('edits made while a save runs', () => {
  it('saves every one, in order, each on the version the one before it made', async () => {
    const ctx = setup();
    ctx.fake.hold();
    const runs = editFast(ctx);
    await vi.waitFor(() => expect(ctx.sent()).toHaveLength(1));
    // The rest wait for it.
    await Promise.resolve();
    expect(ctx.sent()).toHaveLength(1);
    // The four are on screen at once.
    expect(clipsOf(ctx.controller.shown, 'v1')).toEqual([
      [0, 4],
      [4, 5],
      [5, 6],
      [6, 12],
    ]);
    expect(clipsOf(ctx.controller.shown, 'a1')).toEqual([[10, 12]]);

    ctx.fake.release();
    await Promise.all(runs);
    expect(ctx.sent()).toEqual([
      { from: 'v1', what: 'Split clips' },
      { from: 'v2', what: 'Split clips' },
      { from: 'v3', what: 'Move a clip' },
      { from: 'v4', what: 'Trim the end to the playhead' },
    ]);
    expect(clipsOf(ctx.session.timeline, 'v1')).toEqual([
      [0, 4],
      [4, 5],
      [5, 6],
      [6, 12],
    ]);
    expect(clipsOf(ctx.session.timeline, 'a1')).toEqual([[10, 12]]);
    expect(toast.error).not.toHaveBeenCalled();
    expect(ctx.controller.busy).toBe(false);
  });

  it('takes them back one by one with undo pressed as fast', async () => {
    const ctx = setup();
    ctx.fake.hold();
    const runs = editFast(ctx);
    const undos = [1, 2, 3, 4].map(() => ctx.controller.run('undo'));
    ctx.fake.release();
    await Promise.all([...runs, ...undos]);
    expect(ctx.fake.engine.historyEdit.mock.calls.map((call) => call[1])).toEqual([
      'v5',
      'v4',
      'v3',
      'v2',
    ]);
    expect(clipsOf(ctx.session.timeline, 'v1')).toEqual(clipsOf(start, 'v1'));
    expect(clipsOf(ctx.session.timeline, 'a1')).toEqual(clipsOf(start, 'a1'));
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('says so when a save is refused, and when an edit queued on it then no longer fits', async () => {
    const ctx = setup();
    ctx.fake.engine.proposeChangeSummary.mockRejectedValueOnce(new Error('the clip moved'));
    ctx.session.selectedClipIds = ['b'];
    ctx.session.playhead = 5;
    const split = ctx.controller.run('blade');
    // The right half the refused split was to make, moved.
    const right = ctx.controller.base!.tracks[0].clips[2].id;
    const move = ctx.controller.commit(
      [{ op: 'moveClip', clipId: right, timelineIn: 20 }],
      'Move a clip'
    );
    const mute = ctx.controller.toggleTrack(start.tracks[1], 'muted');
    await Promise.all([split, move, mute]);

    expect(toast.error).toHaveBeenCalledWith('the clip moved');
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/^Move a clip: not saved\./));
    expect(await move).toBe(false);
    // The edit that still fits is saved.
    expect(ctx.sent().map((s) => s.what)).toEqual(['Split clips', 'Mute a1']);
    expect(ctx.session.timeline!.tracks[1].muted).toBe(true);
    expect(ctx.controller.shown).toEqual(ctx.session.timeline);
  });
});
