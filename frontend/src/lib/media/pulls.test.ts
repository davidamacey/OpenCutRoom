// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Job } from '#lib/api/jobs.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { Pulls } from './pulls.svelte.js';

const job = (state: Job['state'], extra: Partial<Job> = {}) =>
  ({ id: 'j', state, progress: 1, ...extra }) as Job;

beforeEach(() => {
  toast.items = [];
});

describe('Pulls', () => {
  it('says which picks were not copied, then tells the bin to read again', async () => {
    const done = vi.fn();
    const pulls = new Pulls(done);
    await pulls.follow(
      job('succeeded', {
        result: { failed: [{ image_id: 'x', reason: 'The original file is missing.' }] },
      })
    );
    expect(toast.items.map((t) => t.text)).toEqual([
      '1 item was not added: The original file is missing.',
    ]);
    expect(done).toHaveBeenCalledOnce();
    expect(pulls.active).toBe(0);
  });

  it('says why a pull failed, and still reads again for what it did copy', async () => {
    const done = vi.fn();
    const pulls = new Pulls(done);
    await pulls.follow(job('failed', { error: 'OpenProcessor did not answer.' }));
    expect(toast.items.map((t) => t.text)).toEqual(['OpenProcessor did not answer.']);
    expect(done).toHaveBeenCalledOnce();
  });
});
