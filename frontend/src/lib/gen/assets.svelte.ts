// The files generated into one project: the engine's media list, kept current from its events.
import type { MediaAsset } from '@scarlet/timeline';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { GENERATED_BY } from './form.js';

export class GeneratedAssets {
  items = $state.raw<MediaAsset[]>([]);
  error = $state<string | null>(null);

  constructor(readonly projectId: string) {}

  /** Load the list and follow the engine; returns the stop function. */
  start(): () => void {
    void this.refresh();
    const release = engineEvents.subscribe(this.projectId);
    const off = engineEvents.on((event) => {
      if (event.projectId === this.projectId && event.type.startsWith('media.'))
        void this.refresh();
    });
    return () => {
      off();
      release();
    };
  }

  async refresh(): Promise<void> {
    try {
      const { media } = await engine.media(this.projectId);
      this.items = media.filter((m) => m.provenance?.name === GENERATED_BY).reverse();
      this.error = null;
    } catch (e) {
      this.error = engineError(e);
    }
  }
}
