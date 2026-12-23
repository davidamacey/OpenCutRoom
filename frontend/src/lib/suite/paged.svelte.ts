// One cursor list being read page by page. A newer `load` makes answers to older calls count for nothing.
import type { Page } from './types.js';

export class Paged<T> {
  items = $state<T[]>([]);
  loading = $state(false);
  error = $state<Error | null>(null);
  cursor = $state<string | null>(null);

  #fetch: ((cursor: string | null) => Promise<Page<T>>) | null = null;
  #generation = 0;

  /** Start the list again. */
  load(fetch: (cursor: string | null) => Promise<Page<T>>): Promise<void> {
    this.#fetch = fetch;
    this.#generation += 1;
    this.items = [];
    this.cursor = null;
    this.loading = false;
    return this.#read(null);
  }

  more(): Promise<void> {
    if (this.loading || !this.cursor) return Promise.resolve();
    return this.#read(this.cursor);
  }

  retry(): Promise<void> {
    return this.#read(this.cursor);
  }

  async #read(cursor: string | null): Promise<void> {
    if (!this.#fetch) return;
    const generation = this.#generation;
    this.loading = true;
    this.error = null;
    try {
      const page = await this.#fetch(cursor);
      if (generation !== this.#generation) return;
      this.items = [...this.items, ...page.items];
      this.cursor = page.next_cursor;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.error = error instanceof Error ? error : new Error(String(error));
    } finally {
      if (generation === this.#generation) this.loading = false;
    }
  }
}
