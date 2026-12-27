// What is known of a project's media: captions, people, places, and the editor's rating and keywords.
import { SvelteMap } from 'svelte/reactivity';
import type { Marks, MediaFactsItem } from '#lib/api/generated/types.gen.js';
import { errorMessage } from '#lib/api/http.js';
import { JobFollower } from '#lib/api/jobFollower.svelte.js';
import type { Job } from '#lib/api/jobs.js';
import { coalesce } from '#lib/editor/coalesce.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { suite } from '#lib/suite/api.js';

export class MediaFacts {
  byId = $state.raw<ReadonlyMap<string, MediaFactsItem>>(new SvelteMap());
  error = $state<string | null>(null);
  /** The server's job reading what is missing; its end is a reason to read again. */
  readonly #reading = new JobFollower();
  #followed: string | null = null;
  #stopped = false;

  constructor(readonly projectId: string) {}

  /** Read every page. */
  readonly load = coalesce(async () => {
    const byId = new SvelteMap<string, MediaFactsItem>();
    try {
      let cursor: string | null = null;
      let job: unknown = null;
      do {
        const page = await suite.facts(this.projectId, cursor);
        for (const item of page.items) byId.set(item.media_id, item);
        job = page.job ?? job;
        cursor = page.next_cursor ?? null;
      } while (cursor);
      this.byId = byId;
      this.error = null;
      void this.#follow(job as Job | null);
    } catch (e) {
      this.error = errorMessage(e);
    }
  });

  async #follow(job: Job | null): Promise<void> {
    if (!job || this.#stopped || job.id === this.#followed || this.#reading.active) return;
    this.#followed = job.id;
    await this.#reading.run(async () => job);
    if (!this.#stopped) await this.load();
  }

  /** Set the rating and keywords of one file, in place of the ones before. */
  async mark(mediaId: string, marks: Marks): Promise<void> {
    const keywords = (marks.keywords ?? []).map((k) => k.trim()).filter(Boolean);
    try {
      const kept = await suite.mark(this.projectId, mediaId, { rating: marks.rating, keywords });
      const known = this.byId.get(mediaId);
      if (!known) return void (await this.load());
      this.byId = new SvelteMap(this.byId).set(mediaId, {
        ...known,
        rating: kept.rating,
        keywords: kept.keywords ?? [],
      });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  stop(): void {
    this.#stopped = true;
    this.#reading.stop();
  }
}
