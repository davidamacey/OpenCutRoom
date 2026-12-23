// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { startHandoff, type Job } from './api.js';
import FilmExport from './FilmExport.svelte';
import { JobRun } from './jobRun.svelte.js';
import { resultLines } from './results.js';

const job = (over: Partial<Job> = {}): Job => ({
  id: 'j1',
  state: 'queued',
  progress: 0,
  message: null,
  result: null,
  error: null,
  ...over,
});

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

describe('export calls', () => {
  it('posts the handoff and returns its job', async () => {
    fetchMock.mockResolvedValue(answer({ job: job() }, 202));

    await expect(startHandoff('p 1', { version: 'v7', processed_audio: true })).resolves.toEqual(
      job()
    );

    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe(`${location.origin}/api/projects/p%201/exports/handoff`);
    expect(init?.method).toBe('POST');
    expect(JSON.parse(String(init?.body))).toEqual({ version: 'v7', processed_audio: true });
  });

  it("throws the server's sentence", async () => {
    fetchMock.mockResolvedValue(
      answer({ error: { code: 'export_not_configured', message: 'set a films folder first' } }, 409)
    );

    await expect(startHandoff('p1', { version: 'v7', processed_audio: false })).rejects.toThrow(
      'set a films folder first'
    );
  });
});

describe('JobRun', () => {
  it('polls until the job ends, then stops', async () => {
    fetchMock
      .mockResolvedValueOnce(answer(job({ state: 'running', progress: 0.4 })))
      .mockResolvedValueOnce(answer(job({ state: 'succeeded', progress: 1 })));
    const run = new JobRun();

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
    const run = new JobRun();

    await run.start(async () => job());
    await vi.advanceTimersByTimeAsync(1000);
    expect(run.error).toBe('offline');
    await vi.advanceTimersByTimeAsync(1000);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1000);

    expect(run.error).toBeNull();
    expect(run.job?.state).toBe('failed');
  });

  it('does not start a second job over a running one', async () => {
    const begin = vi.fn(async () => job());
    const run = new JobRun();

    await run.start(begin);
    await run.start(begin);
    run.stop();

    expect(begin).toHaveBeenCalledTimes(1);
  });
});

describe('resultLines', () => {
  it('says where the film went and what the library did', () => {
    expect(
      resultLines({ film: 'Trip.mp4', bytes: 2_500_000, ingest: { state: 'left_for_scan' } })
    ).toEqual([
      'Saved Trip.mp4 (2.5 MB) in the films folder.',
      expect.stringContaining('waits for OpenProcessor'),
    ]);
    expect(
      resultLines({ film: 'T.mp4', bytes: 1, ingest: { state: 'failed', message: 'busy' } })[1]
    ).toBe('OpenProcessor did not take it: busy. The film is saved.');
  });

  it('gives the handoff folder as the Mac sees it', () => {
    const lines = resultLines({
      folder: 'Trip 2026-12-22',
      mac_folder: '/Volumes/exports/Trip 2026-12-22',
      files: 3,
      bytes: 7,
      processed_audio: false,
    });

    expect(lines[1]).toContain('/Volumes/exports/Trip 2026-12-22');
    expect(lines[2]).toContain('silent');
    expect(resultLines(null)).toEqual([]);
  });
});

describe('FilmExport', () => {
  it('exports the shown version with the chosen level and library choice', async () => {
    fetchMock.mockResolvedValue(answer({ job: job() }, 202));
    const el = mountUi(FilmExport, { projectId: 'p1', version: 'v7' });

    el.querySelector<HTMLButtonElement>('[data-value="original"]')!.click();
    el.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    flushSync();
    el.querySelector<HTMLButtonElement>('button.btn-primary')!.click();
    await vi.advanceTimersByTimeAsync(0);

    expect(JSON.parse(String(fetchMock.mock.calls[0][1]?.body))).toEqual({
      version: 'v7',
      quality: 'original',
      ingest: false,
    });
  });
});
