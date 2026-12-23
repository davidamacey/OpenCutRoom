import { beforeEach, describe, expect, it, vi } from 'vitest';
import { engine } from '#lib/engine/client.js';
import { ChatStore } from './chatStore.svelte';

const listeners = vi.hoisted(() => new Set<(event: unknown) => void>());
vi.mock('#lib/engine/client.js', () => ({
  engine: {
    skills: vi.fn(async () => ({ skills: [{ id: 'skl_1', name: 'captions', enabled: true }] })),
    tasks: vi.fn(async () => ({ tasks: [], conversation: {} })),
    changes: vi.fn(async () => ({ changes: [] })),
    hosts: vi.fn(async () => ({ hosts: [] })),
  },
  engineError: (e: Error) => e.message,
}));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: {
    subscribe: () => () => {},
    on: (listener: (event: unknown) => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  },
}));
vi.mock('#lib/api/http.js', () => ({ apiGet: vi.fn(async () => ({})) }));

const skills = vi.mocked(engine.skills);

beforeEach(() => listeners.clear());

describe('the skills list', () => {
  it('is not read when the chat opens, only once the composer is used, and once for the page', async () => {
    const first = new ChatStore('p1');
    await first.load();
    expect(skills).not.toHaveBeenCalled();

    await first.wantSkills();
    expect(first.skills.map((s) => s.id)).toEqual(['skl_1']);
    // Another editor later in the same page: the list is the same for every project.
    const second = new ChatStore('p2');
    await second.wantSkills();
    expect(second.skills).toHaveLength(1);
    expect(skills).toHaveBeenCalledTimes(1);
  });

  it('is read again when a skill changes', async () => {
    const store = new ChatStore('p1');
    const stop = store.start();
    await store.wantSkills();
    const before = skills.mock.calls.length;
    for (const listener of listeners) listener({ type: 'skill.updated' });
    await vi.waitFor(() => expect(skills).toHaveBeenCalledTimes(before + 1));
    stop();
  });
});
