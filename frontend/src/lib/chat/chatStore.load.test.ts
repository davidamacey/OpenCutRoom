import { beforeEach, describe, expect, it, vi } from 'vitest';
import { engine } from '#lib/engine/client.js';
import { ChatStore } from './chatStore.svelte';

const listeners = vi.hoisted(() => new Set<(event: unknown) => void>());
vi.mock('#lib/engine/client.js', () => ({
  engine: { tasks: vi.fn(), changes: vi.fn(), hosts: vi.fn() },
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

type Tasks = Awaited<ReturnType<typeof engine.tasks>>;
const tasks = vi.mocked(engine.tasks);
const listed = (...ids: string[]) =>
  ({
    tasks: ids.map((id) => ({ id, projectId: 'p1', state: 'done', createdAt: id })),
    conversation: {},
  }) as unknown as Tasks;
const ids = (store: ChatStore) => store.data.tasks.map((t) => t.id).sort();
const emit = (event: unknown) => listeners.forEach((listener) => listener(event));

beforeEach(() => {
  listeners.clear();
  tasks.mockReset().mockResolvedValue(listed('t1'));
  vi.mocked(engine.changes).mockResolvedValue({ changes: [] });
  vi.mocked(engine.hosts).mockResolvedValue({ hosts: [] });
});

describe('ChatStore: load and reconnect', () => {
  it('keeps an event that arrived while the lists were being read', async () => {
    let answer = (_: Tasks) => {};
    tasks.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const store = new ChatStore('p1');
    const stop = store.start();
    const loading = store.load();
    emit({
      type: 'task.updated',
      projectId: 'p1',
      task: { id: 't2', projectId: 'p1', state: 'running', createdAt: 't2' },
    });
    answer(listed('t1'));
    await loading;
    expect(ids(store)).toEqual(['t1', 't2']);
    expect(store.loading).toBe(false);
    stop();
  });

  it('reads again after a reconnect, and only for its own project', async () => {
    const store = new ChatStore('p1');
    const stop = store.start();
    await store.load();
    tasks.mockResolvedValue(listed('t1', 't3'));
    emit({ type: 'project.subscribed', projectId: 'other' });
    expect(tasks).toHaveBeenCalledTimes(1);
    emit({ type: 'project.subscribed', projectId: 'p1' });
    await vi.waitFor(() => expect(ids(store)).toEqual(['t1', 't3']));
    stop();
  });

  it('says why a read failed, keeps what it had, and clears it on the next good one', async () => {
    const store = new ChatStore('p1');
    await store.load();
    tasks.mockRejectedValueOnce(new Error('offline'));
    await store.load();
    expect(store.error).toBe('offline');
    expect(ids(store)).toEqual(['t1']);
    expect(store.loading).toBe(false);
    await store.load();
    expect(store.error).toBeNull();
  });

  it('lets only the latest read land', async () => {
    let old = (_: Tasks) => {};
    tasks.mockReturnValueOnce(new Promise((resolve) => (old = resolve)));
    const store = new ChatStore('p1');
    const first = store.load();
    tasks.mockResolvedValue(listed('t2'));
    await store.load();
    old(listed('t1'));
    await first;
    expect(ids(store)).toEqual(['t2']);
  });
});
