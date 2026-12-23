// The cues of the recordings on screen, read once per session (a button reads them again), and the filter the cue
// lane and the timeline markers share.
import { SvelteMap } from 'svelte/reactivity';
import { errorMessage } from '#lib/api/http.js';
import { cuesApi, type CueList } from './api.js';
import { defaultFilter, type CueFilter } from './filter.js';

export class CueStore {
  readonly byMedia = new SvelteMap<string, CueList>();
  readonly errors = new SvelteMap<string, string>();
  readonly loading = new SvelteMap<string, boolean>();
  filter = $state<CueFilter>(defaultFilter());
  /** Markers on the timeline; off until turned on. */
  markers = $state(false);

  /** Reads one recording's cues unless they are read already (or `again`). */
  async load(project: string, media: string, again = false): Promise<void> {
    if (this.loading.get(media) || (!again && this.byMedia.has(media))) return;
    this.loading.set(media, true);
    try {
      this.byMedia.set(media, await cuesApi.list(project, media));
      this.errors.delete(media);
    } catch (e) {
      this.errors.set(media, errorMessage(e));
    } finally {
      this.loading.delete(media);
    }
  }

  async link(project: string, media: string, fileUuid: string): Promise<void> {
    await cuesApi.link(project, media, fileUuid);
    await this.load(project, media, true);
  }

  async unlink(project: string, media: string): Promise<void> {
    await cuesApi.unlink(project, media);
    await this.load(project, media, true);
  }
}

export const cueStore = new CueStore();
