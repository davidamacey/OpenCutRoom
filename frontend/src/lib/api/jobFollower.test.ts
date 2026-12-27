// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { JobFollower } from './jobFollower.svelte.js';
import type { Job } from './jobs.js';

const job = (over: Partial<Job> = {}) =>
  ({ id: 'j1', state: 'queued', progress: 0, ...over }) as Job;
const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('fetch', fetchMock);
});
afterEach(() => {
  fetchMock.mockReset();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('JobFollower', () => {
  it('polls until the job ends, then stops', async () => {
    fetchMock
      .mockResolvedValueOnce(answer(job({ state: 'running', progress: 0.4 })))
      .mockResolvedValueOnce(answer(job({ state: 'succeeded', progress: 1 })));
    const run = new JobFollower();

    await run.start(async () => job());
    expect(run.active).toBe(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(run.job?.progress).toBe(0.4);
    await vi.advanceTimersByTimeAsync(10_000);

    expect(run.job?.state).toBe('succeeded');
    expect(run.active).toBe(false);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it('keeps asking after a lost answer, more slowly', async () => {
    fetchMock
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(answer(job({ state: 'failed', error: 'no space' })));
    const run = new JobFollower();

    await run.start(async () => job());
    await vi.advanceTimersByTimeAsync(1000);
    expect(run.error).toBe('The server did not answer.');
    await vi.advanceTimersByTimeAsync(1000);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1000);

    expect(run.error).toBeNull();
    expect(run.job?.state).toBe('failed');
  });

  it('does not start a second job over a running one', async () => {
    const begin = vi.fn(async () => job());
    const run = new JobFollower();

    await run.start(begin);
    await run.start(begin);
    run.stop();

    expect(begin).toHaveBeenCalledTimes(1);
  });

  it('waits for the result, and says why there is none', async () => {
    fetchMock
      .mockResolvedValueOnce(answer(job({ state: 'succeeded', result: { media_id: 'm1' } })))
      .mockResolvedValueOnce(answer(job({ state: 'failed', error: 'no voice' })));
    const run = new JobFollower();

    const done = run.run(async () => job());
    await vi.advanceTimersByTimeAsync(1000);
    await expect(done).resolves.toEqual({ media_id: 'm1' });
    const failed = run.run(async () => job());
    await vi.advanceTimersByTimeAsync(1000);
    await expect(failed).resolves.toBeNull();
    expect(run.error).toBe('no voice');
  });

  it('answers nothing when the page stops following', async () => {
    const run = new JobFollower();
    const pending = run.run(async () => job({ state: 'running' }));
    await vi.advanceTimersByTimeAsync(0);
    run.stop();
    await expect(pending).resolves.toBeNull();
  });

  it('stops following a job the server no longer knows', async () => {
    const gone = () => answer({ error: { code: 'not_found', message: 'No such job.' } }, 404);
    fetchMock.mockImplementation(async () => gone());
    const run = new JobFollower();

    const done = run.run(async () => job({ state: 'running' }));
    await vi.advanceTimersByTimeAsync(60_000);

    await expect(done).resolves.toBeNull();
    expect(run.active).toBe(false);
    expect(run.error).toBe('No such job.');
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
