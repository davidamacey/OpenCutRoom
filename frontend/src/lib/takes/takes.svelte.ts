// The takes of one clip, newest first, and proposing one for the cut.
import { SvelteMap } from 'svelte/reactivity';
import { errorMessage } from '#lib/api/http.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { listTakes, useTake } from '#lib/gen/api.js';
import type { TakeView } from '#lib/gen/types.js';
import type { ReviewState } from '#lib/review/review.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';

/** A job records its take just after the engine announces the imported file. */
const SETTLE_MS = 1500;

/** The change each take was proposed in, by take id. Kept while the page is open, whichever clip is selected. */
const proposed = new SvelteMap<string, string>();

export class ClipTakes {
  items = $state.raw<TakeView[]>([]);
  nextCursor = $state<string | null>(null);
  error = $state<string | null>(null);
  busy = $state<string | null>(null);
  #later: ReturnType<typeof setTimeout> | undefined;

  constructor(
    readonly projectId: string,
    readonly clipId: string,
    readonly review: Pick<ReviewState, 'items' | 'refresh'>,
    /** The file the clip plays on the editor's timeline, null while that has no such clip. */
    readonly shown: () => string | null,
    readonly openReview: () => void
  ) {}

  /**
   * Load and follow the project; returns the stop function. A save changes no take, only which one is in use, and
   * that is on the timeline already (`inUse`).
   */
  start(): () => void {
    void this.refresh();
    const off = engineEvents.on((event) => {
      if (event.projectId !== this.projectId) return;
      if (event.type !== 'media.updated' && event.type !== 'project.subscribed') return;
      clearTimeout(this.#later);
      this.#later = setTimeout(() => void this.refresh(), SETTLE_MS);
    });
    return () => {
      off();
      clearTimeout(this.#later);
    };
  }

  async refresh(): Promise<void> {
    try {
      const page = await listTakes(this.projectId, this.clipId);
      this.items = page.items;
      this.nextCursor = page.next_cursor;
      this.error = null;
    } catch (e) {
      this.error = errorMessage(e);
    }
  }

  async more(): Promise<void> {
    if (!this.nextCursor) return;
    try {
      const page = await listTakes(this.projectId, this.clipId, this.nextCursor);
      this.items = [...this.items, ...page.items];
      this.nextCursor = page.next_cursor;
    } catch (e) {
      this.error = errorMessage(e);
    }
  }

  /** The clip plays this take; the newest one, should two share a file. */
  inUse(take: TakeView): boolean {
    const shown = this.shown();
    if (shown === null) return take.chosen;
    return this.items.find((t) => t.media_id === shown)?.id === take.id;
  }

  /** The take was proposed and nobody has kept or rejected it yet. */
  waits(takeId: string): boolean {
    const change = proposed.get(takeId);
    return (
      change !== undefined &&
      this.review.items.some((i) => i.itemType === 'pending_change' && i.changeId === change)
    );
  }

  async use(takeId: string): Promise<void> {
    this.busy = takeId;
    try {
      const { change_id } = await useTake(this.projectId, takeId);
      if (change_id) {
        proposed.set(takeId, change_id);
        toast.success('The take waits in Review. Keep it to put it in the cut.', {
          label: 'Open Review',
          run: this.openReview,
        });
      }
      // The change's row must be here before Use is offered again.
      await Promise.all([this.refresh(), this.review.refresh()]);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    this.busy = null;
  }
}
