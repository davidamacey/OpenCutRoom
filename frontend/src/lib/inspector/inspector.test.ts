// The inspector's edits against the timeline's queue: built on what is shown, and in the order they were made.
import { applyOps, type MediaClip, type Project, type Timeline } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { asset, FPS, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { Inspector, type InspectorEngine } from './inspector.svelte';
import { clipOps, effectOps, volumeOps } from './ops';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

const start = timeline([track('v1', 'video', [media('a', 0, 10, 14, { volume: 0.25 })])]);

function setup(first: Timeline = start) {
  let head = first;
  const log: string[] = [];
  const session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: 'v1',
      settings: { fps: FPS },
      media: [asset('m1', 100)],
    } as never as Project,
    timeline: first as Timeline | null,
    playhead: 0,
    selectedClipIds: ['a'],
    range: null,
    refresh: vi.fn(async () => {
      session.timeline = head;
      session.project = { ...session.project, head: head.version } as Project;
    }),
    catchUp: vi.fn(async () => session.refresh()),
  };
  const engine = {
    proposeChangeSummary: vi.fn(async (_: string, body: { ops: never[]; description: string }) => {
      log.push(body.description);
      head = { ...applyOps(head, body.ops), version: `v${log.length + 1}` };
      return { change: { id: 'c', toVersion: head.version } };
    }),
    versions: vi.fn(async () => {
      log.push('undo');
      return { versions: [] };
    }),
  };
  const api = engine as unknown as InspectorEngine;
  const controller = new TimelineController(withPlace(session) as unknown as EditorSession, api);
  const inspector = new Inspector(session as unknown as EditorSession, controller, api);
  const clip = () => head.tracks[0]!.clips[0] as MediaClip;
  return { inspector, controller, engine, log, clip };
}

beforeEach(() => vi.clearAllMocks());

describe('the inspector and the timeline queue', () => {
  it('saves two quick changes before an undo pressed after them', async () => {
    const { inspector, controller, log } = setup();
    await Promise.all([
      inspector.apply((t) => volumeOps(t, 'a', -6), 'Set volume'),
      inspector.apply((t) => clipOps(t, 'a', () => ({ opacity: 0.5 })), 'Set opacity'),
      controller.run('undo'),
    ]);
    expect(log).toEqual(['Set volume', 'Set opacity', 'undo']);
  });

  it('builds each change on the ones still saving', async () => {
    const { inspector, clip } = setup();
    await Promise.all([
      inspector.apply((t) => effectOps(t, 'a', 'blur', { radius: 4 }), 'Set blur'),
      inspector.apply((t) => effectOps(t, 'a', 'vignette', { amount: 0.4 }), 'Set vignette'),
    ]);
    expect(clip().effects.map((e) => e.type)).toEqual(['blur', 'vignette']);
  });

  it('saves the next change without the refused one it was built on', async () => {
    const { inspector, engine, clip } = setup();
    engine.proposeChangeSummary.mockRejectedValueOnce(new Error('refused'));
    const [blur, vignette] = await Promise.all([
      inspector.apply((t) => effectOps(t, 'a', 'blur', { radius: 4 }), 'Set blur'),
      inspector.apply((t) => effectOps(t, 'a', 'vignette', { amount: 0.4 }), 'Set vignette'),
    ]);
    expect([blur, vignette]).toEqual([false, true]);
    expect(clip().effects.map((e) => e.type)).toEqual(['vignette']);
  });

  it('says so when a change cannot be built', async () => {
    const { inspector, engine } = setup();
    const broken = () => {
      throw new Error('no such key');
    };
    expect(await inspector.apply(broken, 'Set volume')).toBe(false);
    expect(toast.error).toHaveBeenCalledWith('no such key');
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });
});

describe('mute', () => {
  it('gives a clip its level back on unmute', async () => {
    const { inspector, clip } = setup();
    await inspector.mute('a', true);
    expect(clip().volume).toBe(0);
    await inspector.mute('a', false);
    expect(clip().volume).toBe(0.25);
    expect(toast.info).not.toHaveBeenCalled();
  });

  it('remembers the newest level, and one turned all the way down', async () => {
    const { inspector, clip } = setup();
    await inspector.mute('a', true);
    await inspector.mute('a', false);
    await inspector.setVolume('a', -6);
    await inspector.setVolume('a', -60);
    expect(clip().volume).toBe(0);
    await inspector.mute('a', false);
    expect(clip().volume).toBeCloseTo(0.5012, 4);
  });

  it('says the level was reset when it does not know it', async () => {
    const silent = timeline([track('v1', 'video', [media('a', 0, 10, 14, { volume: 0 })])]);
    const { inspector, clip } = setup(silent);
    await inspector.mute('a', false);
    expect(clip().volume).toBe(1);
    expect(toast.info).toHaveBeenCalledWith(
      'The level from before the mute is not known here, so the clip plays at 0 dB.'
    );
  });
});
