// The copies from the library under way for this project, each followed to its end.
import { SvelteSet } from 'svelte/reactivity';
import { JobFollower } from '#lib/api/jobFollower.svelte.js';
import type { Job } from '#lib/api/jobs.js';
import { plural } from '#lib/format.js';
import { toast } from '#lib/stores/toast.svelte.js';

interface PullResult {
  failed?: { reason: string }[];
  stopped?: string | null;
}

export class Pulls {
  active = $state(0);
  readonly #followers = new SvelteSet<JobFollower>();

  constructor(readonly ondone: () => void) {}

  async follow(job: Job): Promise<void> {
    const follower = new JobFollower();
    this.#followers.add(follower);
    this.active += 1;
    const result = (await follower.run(async () => job)) as PullResult | null;
    this.active -= 1;
    // Stopped: the page is gone, and nothing is left to tell.
    if (!this.#followers.delete(follower)) return;
    if (follower.error) toast.error(follower.error);
    const failed = result?.failed ?? [];
    if (failed.length) {
      const what = plural(failed.length, 'item');
      toast.error(
        `${what} ${failed.length === 1 ? 'was' : 'were'} not added: ${failed[0]!.reason}`
      );
    }
    if (result?.stopped) toast.error(result.stopped);
    this.ondone();
  }

  /** Stop polling; the jobs go on. */
  stop(): void {
    const following = [...this.#followers];
    this.#followers.clear();
    for (const follower of following) follower.stop();
  }
}
