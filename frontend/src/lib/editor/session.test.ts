// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { engine } from '#lib/engine/client.js';
import { EditorSession } from './session.svelte.js';

type Listener = (event: { type: string; projectId?: string; media?: unknown }) => void;
const listeners = vi.hoisted(() => new Set<unknown>());

vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: {
    on: (listener: unknown) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    subscribe: () => () => {},
  },
}));
vi.mock('#lib/engine/client.js', () => ({
  engine: { workspace: vi.fn() },
  engineError: (e: unknown) => (e as Error).message,
}));

const workspace = vi.mocked(engine.workspace);
const emit = (type: string, projectId: string) => {
  for (const listener of listeners) (listener as Listener)({ type, projectId });
};
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  listeners.clear();
  workspace.mockReset();
  workspace.mockResolvedValue({ project: { id: 'p' }, timeline: null } as never);
});

describe('EditorSession', () => {
  describe('catchUp', () => {
    const answer = (version: string) =>
      ({ project: { id: 'p' }, timeline: { version, tracks: [] } }) as never;

    it('reads nothing when the version is already shown', async () => {
      workspace.mockResolvedValue(answer('v2'));
      const session = new EditorSession('p');
      await session.refresh();
      await session.catchUp('v2');
      expect(workspace).toHaveBeenCalledTimes(1);
    });

    it('waits for a read already under way that brings the version, and reads no more', async () => {
      workspace.mockResolvedValue(answer('v2'));
      const session = new EditorSession('p');
      // An event's read, started after the engine saved.
      void session.refresh();
      await session.catchUp('v2');
      expect(session.timeline?.version).toBe('v2');
      expect(workspace).toHaveBeenCalledTimes(1);
    });

    it('reads again when the read under way was older than the save', async () => {
      workspace.mockResolvedValueOnce(answer('v1')).mockResolvedValue(answer('v2'));
      const session = new EditorSession('p');
      void session.refresh();
      await session.catchUp('v2');
      expect(session.timeline?.version).toBe('v2');
      expect(workspace).toHaveBeenCalledTimes(2);
    });
  });

  it('keeps the timeline and project as read, not wrapped in a deep state proxy', async () => {
    const timeline = { version: 'v1', tracks: [{ id: 't', clips: [{ id: 'c' }] }] };
    const project = { id: 'p', media: [] };
    workspace.mockResolvedValue({ project, timeline } as never);
    const session = new EditorSession('p');
    await session.refresh();
    expect(session.timeline).toBe(timeline);
    expect(session.project).toBe(project);
  });

  it.each(['project.updated', 'media.removed', 'project.subscribed'])(
    'reads the workspace again on %s of its own project only',
    async (type) => {
      const stop = new EditorSession('p').start();
      await settle();
      emit(type, 'other');
      await settle();
      expect(workspace).toHaveBeenCalledTimes(1);
      emit(type, 'p');
      await settle();
      expect(workspace).toHaveBeenCalledTimes(2);
      stop();
      expect(listeners.size).toBe(0);
    }
  );

  it('patches a file in place on media progress and reads the workspace only when its state changes', async () => {
    const asset = { id: 'm', kind: 'video', name: 'a.mp4', path: 'a.mp4', status: 'ingesting' };
    workspace.mockResolvedValue({ project: { id: 'p', media: [asset] }, timeline: null } as never);
    const session = new EditorSession('p');
    const stop = session.start();
    await settle();
    const send = (media: object) => {
      for (const listener of listeners) {
        (listener as Listener)({ type: 'media.updated', projectId: 'p', media });
      }
    };
    for (const fraction of [0.1, 0.5, 0.9]) {
      send({ ...asset, preparation: { stage: 'preview', fraction } });
      await settle();
    }
    expect(workspace).toHaveBeenCalledTimes(1);
    expect(session.project?.media[0]).toMatchObject({ preparation: { fraction: 0.9 } });
    send({ ...asset, status: 'ready', duration: 12 });
    await settle();
    expect(workspace).toHaveBeenCalledTimes(2);
    send({ id: 'new', kind: 'audio', name: 'b.wav', path: 'b.wav' });
    await settle();
    expect(workspace).toHaveBeenCalledTimes(3);
    stop();
  });
});
