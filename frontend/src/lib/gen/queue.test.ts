// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { toast } from '#lib/stores/toast.svelte.js';
import { GenQueue } from './queue.svelte.js';
import type { Job } from './types.js';

const fake = vi.hoisted(() => ({ jobs: [] as unknown[] }));
vi.mock('./api.js', () => ({ listJobs: async () => ({ items: fake.jobs, next_cursor: null }) }));

const job = (state: Job['state'], result: Job['result'] = null) => ({
  id: 'j1',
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

afterEach(() => void (toast.items = []));

describe('GenQueue', () => {
  it('says a filled gap waits in the review: the cut has not changed yet', async () => {
    const queue = new GenQueue('p1');
    fake.jobs = [job('running')];
    await queue.refresh();
    fake.jobs = [job('succeeded', { media_id: 'm', change_id: 'ch1' })];
    await queue.refresh();
    expect(toast.items.at(-1)?.text).toBe(
      "The clip for the gap waits in the editor's Review. Keep it to put it in the cut."
    );
  });
});
