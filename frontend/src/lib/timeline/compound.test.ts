// @vitest-environment jsdom
// Compound clips on the page: made, opened, edited inside and taken apart, against an engine that keeps versions.
import { type Timeline, type TimelineOp } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { engine as client } from '#lib/engine/client.js';
import { openEditor, type OpenEditor } from '#lib/test/openEditor.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { compoundOn, playedThrough } from './compound';
import { replaceWithSource } from './fit';
import { media, timeline, track } from './testFixtures';

vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: { on: () => () => {}, subscribe: () => () => {} },
}));
vi.mock('#lib/engine/client.js', () => ({
  engine: { workspace: vi.fn() },
  engineError: (e: unknown) => (e as Error).message,
}));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

const start: Timeline = timeline([
  track('v1', 'video', [
    media('a', 2, 10, 14),
    media('b', 6, 20, 24),
    media('c', 10, 0, 5, { mediaId: 'm2' }),
  ]),
  track('v2', 'video', [media('logo', 3, 0, 2, { mediaId: 'm2' })]),
]);

const setup = (first = start) => openEditor(first, vi.mocked(client.workspace) as Mock);

async function made({ session, controller }: Pick<OpenEditor, 'session' | 'controller'>) {
  session.selectedClipIds = ['a', 'b', 'logo'];
  await controller.run('makeCompound');
  return session.selectedClipIds[0];
}
const ids = (tl: Timeline | null) => tl?.tracks.map((t) => t.clips.map((c) => c.id));

beforeEach(() => vi.clearAllMocks());

describe('making a compound clip', () => {
  it('puts the selected clips in one and selects it', async () => {
    const it = await setup();
    const clip = await made(it);
    expect(it.session.selectedClipIds).toEqual([clip]);
    expect(ids(it.head())).toEqual([[clip, 'c'], []]);
    expect(it.head().compounds).toMatchObject([{ name: 'Compound clip' }]);
    it.session.selectedClipIds = ['c'];
    await it.controller.run('makeCompound');
    expect(it.head().compounds?.map((c) => c.name)).toEqual(['Compound clip', 'Compound clip 2']);
  });

  it('says why when it cannot, and when nothing is selected', async () => {
    const { session, controller, sent } = await setup();
    await controller.run('makeCompound');
    expect(toast.info).toHaveBeenCalledWith(expect.stringMatching(/Select/));
    const locked = await setup({
      ...start,
      tracks: start.tracks.map((t) => ({ ...t, locked: true })),
    });
    await made(locked);
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/locked/));
    expect(sent()).toEqual([]);
    expect(session.timeline).toEqual(start);
  });
});

describe('one opened', () => {
  it('shows its inside at the same moment, and going back shows the video where it was', async () => {
    const { session, controller, head, ...rest } = await setup();
    const clip = await made({ session, controller });
    session.playhead = 4;
    session.range = { start: 3, end: 5 };
    await controller.run('openCompound');
    const [compound] = head().compounds!;
    expect(session.opened).toMatchObject([{ id: compound.id }]);
    expect(session.shown?.version).toBe(`${head().version}~${compound.id}`);
    expect(ids(controller.base)).toEqual([['a', 'b'], ['logo']]);
    expect([session.playhead, session.range, session.selectedClipIds]).toEqual([2, null, []]);
    expect(session.timeline).toBe(head());

    session.playhead = 3;
    await controller.run('closeCompound');
    expect(session.opened).toEqual([]);
    expect(ids(controller.base)).toEqual([[clip, 'c'], []]);
    expect([session.playhead, session.selectedClipIds]).toEqual([5, [clip]]);
    expect(rest.sent()).toHaveLength(1);
  });

  it('is edited inside, on the video as saved', async () => {
    const it = await setup();
    await made(it);
    await it.controller.run('openCompound');
    const id = it.session.opened[0].id;
    const quieter: TimelineOp = { op: 'updateClip', clipId: 'a', patch: { volume: 0.5 } };
    const move: TimelineOp = { op: 'moveClip', clipId: 'logo', timelineIn: 2 };
    // Two edits, the second made before the first is saved.
    const first = it.controller.commit([quieter], 'Quieter');
    expect(await it.controller.commit([move], 'Move clips')).toBe(true);
    expect(await first).toBe(true);
    expect(it.sent().slice(1)).toEqual([
      { from: 'v2', ops: [{ op: 'editCompound', compoundId: id, ops: [quieter] }] },
      { from: 'v3', ops: [{ op: 'editCompound', compoundId: id, ops: [move] }] },
    ]);
    const inside = it.controller.base!.tracks;
    expect(inside[0].clips[0]).toMatchObject({ id: 'a', volume: 0.5 });
    expect(inside[1].clips[0]).toMatchObject({ id: 'logo', timelineIn: 2 });
  });

  it('opens one inside it, and closes with it when it is gone', async () => {
    const it = await setup();
    await made(it);
    await it.controller.run('openCompound');
    it.session.selectedClipIds = ['logo'];
    await it.controller.run('makeCompound');
    await it.controller.run('openCompound');
    expect(it.session.opened).toHaveLength(2);
    expect(ids(it.controller.base)).toEqual([['logo']]);
    expect(it.session.openedNames).toEqual(['Compound clip', 'Compound clip 2']);
    // The assistant's edit, or an undo, took both away.
    it.put({ ...start, version: 'v9' });
    await it.session.refresh();
    expect(it.session.opened).toEqual([]);
    expect(it.session.shown).toBe(it.session.timeline);
  });

  it('has no captions or loudness of its own', async () => {
    const it = await setup();
    await made(it);
    await it.controller.run('openCompound');
    expect(it.controller.lanes.map((l) => l.kind)).not.toContain('caption');
    const louder: TimelineOp = {
      op: 'setTimeline',
      patch: { audioEffects: [{ type: 'loudnorm', params: { i: -14 }, enabled: true }] },
    };
    expect(await it.controller.commit([louder], 'Set the loudness')).toBe(false);
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/Go back to the whole video/));
    expect(it.sent()).toHaveLength(1);
  });

  it('refuses steps the engine works out on the whole video', async () => {
    const it = await setup();
    await made(it);
    await it.controller.run('openCompound');
    const { ok } = await it.controller.propose([{ op: 'restoreCut', at: 4 }], 'Restore words');
    expect(ok).toBe(false);
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/Go back to the whole video/));
    expect(it.sent()).toHaveLength(1);
  });

  it('gives tools for the whole video its version and place', async () => {
    const it = await setup();
    const clip = await made(it);
    it.session.playhead = 4;
    expect(it.session.place).toEqual({ version: 'v2', playhead: 4, range: null, clipIds: [clip] });
    await it.controller.run('openCompound');
    it.session.selectedClipIds = ['logo'];
    it.session.playhead = 3;
    expect(it.session.place).toEqual({ version: 'v2', playhead: 5, range: null, clipIds: [clip] });
    it.session.seekVideo(11);
    expect([it.session.opened, it.session.playhead]).toEqual([[], 11]);
  });
});

describe('taking one apart', () => {
  it('gives the clips back, selected', async () => {
    const it = await setup();
    await made(it);
    await it.controller.run('breakCompound');
    expect(it.head().tracks).toEqual(start.tracks);
    expect(it.head().compounds).toBeUndefined();
    expect([...it.session.selectedClipIds].sort()).toEqual(['a', 'b', 'logo']);
    expect(toast.info).not.toHaveBeenCalled();
  });

  it('says what came off with it, and why it cannot', async () => {
    const it = await setup();
    const clipId = await made(it);
    await it.controller.commit([{ op: 'updateClip', clipId, patch: { opacity: 0.5 } }], 'Opacity');
    await it.controller.run('breakCompound');
    expect(toast.info).toHaveBeenCalledWith(expect.stringMatching(/opacity/));

    const held = await setup();
    const heldId = await made(held);
    await held.controller.commit(
      [{ op: 'updateClip', clipId: heldId, patch: { reverse: true } }],
      'Reverse'
    );
    await held.controller.run('breakCompound');
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/backwards/));
    held.session.selectedClipIds = ['c'];
    await held.controller.run('breakCompound');
    expect(toast.info).toHaveBeenLastCalledWith(expect.stringMatching(/Select a compound clip/));
  });
});

it('is no file to replace or to match in the source monitor, but has a length to trim within', async () => {
  const { session, controller, sent } = await setup();
  const clip = await made({ session, controller });
  session.sourceMediaId = 'm2';
  await replaceWithSource(controller, 'replace', clip);
  expect(toast.error).toHaveBeenLastCalledWith(expect.stringMatching(/can’t be replaced/));
  session.playhead = 3;
  await controller.run('matchFrame');
  expect(session.sourceMediaId).toBe('m2');
  expect(sent()).toHaveLength(1);
  const { compound } = compoundOn(controller.base, clip)!;
  expect(controller.media.get(compound.id)).toMatchObject({ kind: 'video', duration: 8 });
});

it('finds the words inside one, on the clip that plays them', async () => {
  const it = await setup();
  const clip = await made(it);
  const heard = playedThrough(it.head());
  expect(heard.timeline.tracks.flatMap((t) => t.clips).map((c) => heard.outer(c.id))).toEqual(
    expect.arrayContaining([clip, 'c'])
  );
  expect(playedThrough(start).timeline).toBe(start);
  expect(compoundOn(it.head(), clip)).toMatchObject({ compound: { name: 'Compound clip' } });
  expect(compoundOn(it.head(), 'c')).toBeNull();
});
