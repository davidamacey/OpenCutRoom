// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { engine } from '#lib/engine/client.js';
import { EditorSession } from './session.svelte.js';

type Listener = (event: { type: string; projectId?: string }) => void;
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
  it.each(['project.updated', 'media.updated', 'media.removed', 'project.subscribed'])(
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
});
