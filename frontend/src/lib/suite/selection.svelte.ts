// What is being picked from the library: the new-project dialog and the media bin share it.
import { SvelteMap } from 'svelte/reactivity';
import { pullRequest } from './pick.js';
import type { Item, Memory, PullRequest } from './types.js';

export class LibrarySelection {
  library = $state('');
  tab = $state('albums');
  memory = $state.raw<Memory | null>(null);
  /** The last album or search looked at, offered as a name. */
  source = $state('');
  readonly picked = new SvelteMap<string, Item>();

  readonly fromMemory = $derived(this.tab === 'memories');
  readonly ready = $derived(this.fromMemory ? this.memory !== null : this.picked.size > 0);
  readonly suggested = $derived(
    (this.fromMemory ? this.memory?.title : this.source) || 'Library edit'
  );

  /** Another library: nothing picked in the last one carries over. */
  choose(library: string): void {
    this.library = library;
    this.picked.clear();
    this.memory = null;
    this.source = '';
  }

  toggle(item: Item): void {
    if (!this.picked.delete(item.image_id)) this.picked.set(item.image_id, item);
  }

  request(): PullRequest {
    return this.fromMemory && this.memory
      ? { op_project: this.library, memory_id: this.memory.memory_id }
      : pullRequest(this.library, [...this.picked.values()]);
  }
}
