// The takes of one clip, newest first, and putting one on the timeline.
import { engineEvents } from '#lib/engine/events.svelte.js';
import { listTakes, useTake } from '#lib/gen/api.js';
import type { TakeView } from '#lib/gen/types.js';
import { toast } from '#lib/stores/toast.svelte.js';

/** A job records its take just after the engine announces the imported file. */
const SETTLE_MS = 1500;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

export class ClipTakes {
  items = $state.raw<TakeView[]>([]);
  nextCursor = $state<string | null>(null);
  error = $state<string | null>(null);
  busy = $state<string | null>(null);
  #later: ReturnType<typeof setTimeout> | undefined;

  constructor(
    readonly projectId: string,
    readonly clipId: string
  ) {}

  /** Load and follow the project; returns the stop function. */
  start(): () => void {
    void this.refresh();
    const off = engineEvents.on((event) => {
      if (event.projectId !== this.projectId) return;
      if (event.type !== 'media.updated' && event.type !== 'project.updated') return;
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
      this.error = message(e);
    }
  }

  async more(): Promise<void> {
    if (!this.nextCursor) return;
    try {
      const page = await listTakes(this.projectId, this.clipId, this.nextCursor);
      this.items = [...this.items, ...page.items];
      this.nextCursor = page.next_cursor;
    } catch (e) {
      this.error = message(e);
    }
  }

  async use(takeId: string): Promise<void> {
    this.busy = takeId;
    try {
      const { change_id } = await useTake(this.projectId, takeId);
      if (change_id) toast.success('Take put in the cut; review the change.');
      await this.refresh();
    } catch (e) {
      toast.error(message(e));
    }
    this.busy = null;
  }
}
