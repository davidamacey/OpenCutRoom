// A project nobody has edited has no saved timeline: placing its first clip asks the engine for one.
import { emptyTimeline, type Project, type Timeline } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { SourceMonitorState } from '#lib/editor/source.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController, type ControllerEngine } from './controller.svelte';
import { FPS, asset } from './testFixtures';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

const first: Timeline = { ...emptyTimeline('p1'), version: 'first' };

function setup() {
  const session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: null,
      settings: { fps: FPS },
      media: [asset('m1', 100)],
    } as unknown as Project,
    timeline: null as Timeline | null,
    playhead: 0,
    selectedClipIds: [] as string[],
    range: null,
    refresh: vi.fn(),
    seek: vi.fn(),
    sourceMediaId: 'm1' as string | null,
    source: new SourceMonitorState(),
  };
  const engine = {
    timeline: vi.fn(),
    proposeChangeSummary: vi.fn().mockResolvedValue({ change: { id: 'c', state: 'approved' } }),
    versions: vi.fn().mockResolvedValue({ versions: [] }),
    historyEdit: vi.fn(),
  };
  const controller = new TimelineController(
    withPlace(session) as unknown as EditorSession,
    engine as unknown as ControllerEngine
  );
  return { controller, session, engine };
}

beforeEach(() => vi.clearAllMocks());

describe('the first timeline of a new project', () => {
  it('is made by the engine on the first Append, and the clip goes on it', async () => {
    const { controller, session, engine } = setup();
    engine.timeline.mockResolvedValue({ timeline: first });
    session.refresh.mockImplementation(async () => {
      session.timeline = first;
    });
    expect(await controller.place('append')).toBe(true);
    expect(engine.timeline).toHaveBeenCalledWith('p1');
    const saved = engine.proposeChangeSummary.mock.calls.at(-1)?.[1];
    expect(saved).toMatchObject({ fromVersion: 'first' });
    expect(saved.ops.some((o: { trackId?: string }) => o.trackId === 'v1')).toBe(true);
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('is made when the editor asks for it, once', async () => {
    const { controller, session, engine } = setup();
    engine.timeline.mockResolvedValue({ timeline: first });
    session.refresh.mockImplementation(async () => {
      session.timeline = first;
    });
    expect(await controller.ensureTimeline()).toMatchObject({ version: 'first' });
    expect(await controller.ensureTimeline()).toMatchObject({ version: 'first' });
    expect(engine.timeline).toHaveBeenCalledTimes(1);
  });

  it('is made for the first marker', async () => {
    const { controller, session, engine } = setup();
    engine.timeline.mockResolvedValue({ timeline: first });
    session.refresh.mockImplementation(async () => {
      session.timeline = first;
    });
    await controller.run('addMarker');
    expect(engine.proposeChangeSummary.mock.calls.at(-1)?.[1].ops).toMatchObject([
      { op: 'addMarker', marker: { time: 0 } },
    ]);
  });

  it('is made for imported captions', async () => {
    const { controller, session, engine } = setup();
    engine.timeline.mockResolvedValue({ timeline: first });
    session.refresh.mockImplementation(async () => {
      session.timeline = first;
    });
    await controller.importSrt(new File(['1\n00:00:01,000 --> 00:00:02,000\nhi'], 'a.srt'));
    expect(engine.proposeChangeSummary.mock.calls.at(-1)?.[1]).toMatchObject({
      fromVersion: 'first',
      description: 'Import captions',
    });
  });

  it('is tried again after the engine could not make one', async () => {
    const { controller, session, engine } = setup();
    engine.timeline.mockRejectedValueOnce(new Error('engine down')).mockResolvedValue({});
    expect(await controller.ensureTimeline()).toBeNull();
    expect(controller.starting).toBe(false);
    session.refresh.mockImplementation(async () => {
      session.timeline = first;
    });
    const again = controller.ensureTimeline();
    expect(controller.starting).toBe(true);
    expect(await again).toMatchObject({ version: 'first' });
  });

  it('says the timeline is missing, not the source, when the engine cannot make one', async () => {
    const { controller, engine } = setup();
    engine.timeline.mockRejectedValue(new Error('engine down'));
    expect(await controller.place('append')).toBe(false);
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith(
      'This project has no timeline yet, and the engine could not start one: engine down'
    );
    expect(toast.error).not.toHaveBeenCalledWith('Open a file in the source monitor first.');
  });

  it('still asks for a file when none is open in the source monitor', async () => {
    const { controller, session, engine } = setup();
    session.sourceMediaId = null;
    expect(await controller.place('insert')).toBe(false);
    expect(engine.timeline).not.toHaveBeenCalled();
    expect(toast.error).toHaveBeenCalledWith('Open a file in the source monitor first.');
  });
});
