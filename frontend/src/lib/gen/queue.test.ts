// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from '#lib/stores/toast.svelte.js';
import { cancelJob, generate, listJobs } from './api.js';
import { GenQueue } from './queue.svelte.js';
import type { GenRequest, Job } from './types.js';

vi.mock('./api.js', () => ({ listJobs: vi.fn(), generate: vi.fn(), cancelJob: vi.fn() }));
const list = vi.mocked(listJobs);
const answers = (...jobs: Job[]) => list.mockResolvedValue({ items: jobs, next_cursor: null });

const job = (state: Job['state'], result: Job['result'] = null, id = 'j1'): Job => ({
  id,
  kind: 'gen_video',
  project: 'p1',
  state,
  progress: 0,
  message: null,
  result,
  error: null,
  created_at: 1,
  updated_at: 1,
});
const request = { video: true, params: { prompt: 'a dog' } } as GenRequest;

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
});
afterEach(() => {
  toast.items = [];
  vi.useRealTimers();
});

describe('GenQueue', () => {
  it('says a filled gap waits in the review: the cut has not changed yet', async () => {
    const queue = new GenQueue('p1');
    answers(job('running'));
    await queue.refresh();
    answers(job('succeeded', { media_id: 'm', change_id: 'ch1' }));
    await queue.refresh();
    expect(toast.items.at(-1)?.text).toBe(
      "The clip for the gap waits in the editor's Review. Keep it to put it in the cut."
    );
  });

  it('keeps the newer answer when an older one arrives after it', async () => {
    let late = (_: Awaited<ReturnType<typeof listJobs>>) => {};
    list.mockReturnValueOnce(new Promise((resolve) => (late = resolve)));
    const queue = new GenQueue('p1');
    const older = queue.refresh();
    answers(job('succeeded'));
    await queue.refresh();
    late({ items: [job('running')], next_cursor: null });
    await older;
    expect(queue.jobs.map((j) => j.state)).toEqual(['succeeded']);
  });

  it('ignores the failure of a read a newer one overtook', async () => {
    let fail = (_: Error) => {};
    list.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
    const queue = new GenQueue('p1');
    const older = queue.refresh();
    answers();
    await queue.refresh();
    fail(new Error('offline'));
    await older;
    expect(queue.error).toBeNull();
  });

  it('polls while a job runs or the list cannot be read, and stops with the page', async () => {
    vi.useFakeTimers();
    list.mockRejectedValueOnce(new Error('offline'));
    answers(job('running'));
    const queue = new GenQueue('p1');
    const stop = queue.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(queue.error).toBe('offline');
    await vi.advanceTimersByTimeAsync(2000);
    expect(queue.error).toBeNull();
    expect(list).toHaveBeenCalledTimes(2);
    stop();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('remembers what it sent, so a failed job can be sent again', async () => {
    answers();
    vi.mocked(generate).mockResolvedValue(job('queued'));
    const queue = new GenQueue('p1');
    expect(await queue.submit(request)).toBe(true);
    const later = new GenQueue('p1');
    later.start()();
    await later.retry('j1');
    expect(generate).toHaveBeenLastCalledWith('p1', request);
  });

  it('says why a request or a cancel was refused', async () => {
    answers();
    vi.mocked(generate).mockRejectedValue(new Error('queue full'));
    vi.mocked(cancelJob).mockRejectedValue(new Error('already done'));
    const queue = new GenQueue('p1');
    expect(await queue.submit(request)).toBe(false);
    await queue.cancel('j1');
    expect(toast.items.map((t) => t.text)).toEqual(['queue full', 'already done']);
  });
});
