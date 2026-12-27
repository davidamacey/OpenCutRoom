import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { MediaAsset } from '@scarlet/timeline';
import { engine } from '#lib/engine/client.js';
import { TranscriptStore } from './transcriptStore.svelte.js';

vi.mock('#lib/engine/client.js', () => ({
  engine: { transcript: vi.fn() },
  engineError: (e: Error) => e.message,
}));
const read = vi.mocked(engine.transcript);
type Read = Awaited<ReturnType<typeof engine.transcript>>;
const words = (id: string, aligning = false) => ({ id, aligning, segments: [] }) as unknown as Read;
const file = (id: string, over: Partial<MediaAsset> = {}) =>
  ({ id, transcriptId: `trn_${id}`, ...over }) as MediaAsset;

beforeEach(() => read.mockReset().mockImplementation(async (id) => words(id)));

describe('TranscriptStore', () => {
  it('reads each recording with words once, until its words change', async () => {
    const store = new TranscriptStore();
    await store.load([file('a'), file('b', { transcriptId: undefined })]);
    await store.load([file('a')]);
    expect(read).toHaveBeenCalledTimes(1);
    await store.load([file('a', { transcriptId: 'trn_2' })]);
    expect(read).toHaveBeenCalledTimes(2);
    expect(store.byMedia.has('a')).toBe(true);
    expect(store.loading).toBe(false);
  });

  it('reads words still being aligned again on the next change', async () => {
    read.mockResolvedValueOnce(words('a', true));
    const store = new TranscriptStore();
    await store.load([file('a')]);
    await store.load([file('a')]);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('keeps one request at a time, and the latest list wins', async () => {
    let first = (_: Read) => {};
    read.mockReturnValueOnce(new Promise((resolve) => (first = resolve)));
    const store = new TranscriptStore();
    const loading = store.load([file('a'), file('b')]);
    void store.load([file('c')]);
    expect(read).toHaveBeenCalledTimes(1);
    expect(store.loading).toBe(true);
    first(words('a'));
    await loading;
    expect(read.mock.calls.map(([id]) => id)).toEqual(['a', 'c']);
  });

  it('keeps why a read failed until one works, and goes on to the next', async () => {
    read.mockRejectedValueOnce(new Error('gone'));
    const store = new TranscriptStore();
    await store.load([file('a'), file('b')]);
    expect(store.errors.get('a')).toBe('gone');
    expect(store.byMedia.has('b')).toBe(true);
    await store.load([file('a')]);
    expect(store.errors.has('a')).toBe(false);
  });
});
