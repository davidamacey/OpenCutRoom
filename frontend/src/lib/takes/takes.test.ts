// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { listTakes, useTake } from '#lib/gen/api.js';
import { item } from '#lib/review/itemFixture.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { ClipTakes } from './takes.svelte.js';

type Listener = (event: { type: string; projectId?: string }) => void;
const listeners = vi.hoisted(() => new Set<unknown>());
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: {
    on: (listener: unknown) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  },
}));
vi.mock('#lib/gen/api.js', () => ({ listTakes: vi.fn(), useTake: vi.fn() }));
vi.mock('#lib/stores/toast.svelte.js', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

const list = vi.mocked(listTakes);
const use = vi.mocked(useTake);
const take = (id: string, chosen = false) => ({ id, media_id: `m-${id}`, chosen }) as never;
const emit = (type: string, projectId = 'p') => {
  for (const listener of listeners) (listener as Listener)({ type, projectId });
};

/** The takes of clip `c`, which plays `shown` (null: the timeline is not read yet, or no longer has it). */
function setup(shown: string | null = null) {
  const review = { items: [] as ReturnType<typeof item>[], refresh: vi.fn(async () => {}) };
  const clip = { shown };
  const takes = new ClipTakes('p', 'c', review, () => clip.shown, vi.fn());
  return { takes, review, clip };
}
const inUse = (takes: ClipTakes) => takes.items.filter((t) => takes.inUse(t)).map((t) => t.id);

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  listeners.clear();
  list.mockResolvedValue({ items: [take('2'), take('1', true)], next_cursor: 'more' });
  return () => vi.useRealTimers();
});

describe('ClipTakes', () => {
  it('marks the take the clip on the timeline plays, and follows it without another read', async () => {
    const { takes, clip } = setup('m-1');
    await takes.refresh();
    expect(inUse(takes)).toEqual(['1']);
    clip.shown = 'm-2';
    expect(inUse(takes)).toEqual(['2']);
    clip.shown = 'something else';
    expect(inUse(takes)).toEqual([]);
    expect(list).toHaveBeenCalledTimes(1);
  });

  it("goes by the server's answer while the timeline is not there", async () => {
    const { takes } = setup(null);
    await takes.refresh();
    expect(inUse(takes)).toEqual(['1']);
  });

  it('reads the list again for a new file, once for a burst, and not for a save', async () => {
    const { takes } = setup();
    const stop = takes.start();
    await vi.runAllTimersAsync();
    expect(list).toHaveBeenCalledTimes(1);
    emit('project.updated');
    emit('media.updated', 'other');
    await vi.runAllTimersAsync();
    expect(list).toHaveBeenCalledTimes(1);
    emit('media.updated');
    emit('media.updated');
    await vi.runAllTimersAsync();
    expect(list).toHaveBeenCalledTimes(2);
    emit('media.updated');
    stop();
    await vi.runAllTimersAsync();
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('adds older takes after the ones listed', async () => {
    const { takes } = setup();
    await takes.refresh();
    list.mockResolvedValue({ items: [take('0')], next_cursor: null });
    await takes.more();
    expect(list).toHaveBeenLastCalledWith('p', 'c', 'more');
    expect(takes.items.map((t) => t.id)).toEqual(['2', '1', '0']);
    await takes.more();
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('waits in Review from Use until the change is decided', async () => {
    const { takes, review } = setup();
    use.mockResolvedValue({ take: {}, change_id: 'ch' } as never);
    const using = takes.use('2');
    expect(takes.busy).toBe('2');
    await using;
    expect(takes.busy).toBeNull();
    review.items = [item({ itemType: 'pending_change', changeId: 'ch' })];
    expect(takes.waits('2')).toBe(true);
    expect(takes.waits('1')).toBe(false);
    review.items = [];
    expect(takes.waits('2')).toBe(false);
  });

  it('says why a take could not be used or the list not read', async () => {
    const { takes } = setup();
    use.mockRejectedValue(new Error('No such take.'));
    await takes.use('2');
    expect(toast.error).toHaveBeenCalledWith('No such take.');
    expect(takes.busy).toBeNull();
    list.mockRejectedValue(new Error('Server down.'));
    await takes.refresh();
    expect(takes.error).toBe('Server down.');
  });
});
