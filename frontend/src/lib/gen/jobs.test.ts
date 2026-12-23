import { describe, expect, it } from 'vitest';
import { finished, generationJobs, readRequests, remember } from './jobs.js';
import type { Job, JobState } from './types.js';

const job = (id: string, state: JobState, over: Partial<Job> = {}): Job => ({
  id,
  kind: 'gen_video',
  project: 'p1',
  state,
  progress: 0,
  message: null,
  result: null,
  error: null,
  created_at: 0,
  updated_at: 0,
  ...over,
});

describe('generationJobs', () => {
  it("keeps this project's generation jobs, newest first", () => {
    const jobs = [
      job('old', 'queued', { created_at: 1 }),
      job('new', 'queued', { created_at: 2 }),
      job('film', 'queued', { kind: 'film_export' }),
      job('other', 'queued', { project: 'p2' }),
    ];
    expect(generationJobs(jobs, 'p1').map((j) => j.id)).toEqual(['new', 'old']);
  });
});

describe('finished', () => {
  it('reports a job once, when it goes from active to succeeded', () => {
    const before = [job('a', 'running'), job('b', 'succeeded'), job('c', 'queued')];
    const after = [job('a', 'succeeded'), job('b', 'succeeded'), job('c', 'failed')];
    expect(finished(before, after).map((j) => j.id)).toEqual(['a']);
    expect(finished(after, after)).toEqual([]);
  });
});

describe('requests', () => {
  const request = { video: true, params: { prompt: 'x' } };

  it('round-trips and keeps the last fifty', () => {
    let list = readRequests(null);
    for (let i = 0; i < 60; i++) list = remember(list, `j${i}`, request);
    expect(list).toHaveLength(50);
    expect(list[0][0]).toBe('j10');
    expect(readRequests(JSON.stringify(list))).toEqual(list);
  });

  it('ignores broken storage', () => {
    expect(readRequests('{')).toEqual([]);
    expect(readRequests('{"a":1}')).toEqual([]);
    expect(readRequests('[["j", {}], 3]')).toEqual([]);
  });
});
