// The media of one project, kept current from the engine's events, and the two ways in: a path on the server, or an
// upload.
import { ScarletApiError } from '@scarlet/shared';
import type { MediaAsset } from '@scarlet/timeline';
import { coalesce } from '#lib/editor/coalesce.js';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents, type EngineEvent } from '#lib/engine/events.svelte.js';
import { upsertMedia } from '#lib/media/state.js';
import { toast } from '#lib/stores/toast.svelte.js';

/** A headless engine copies from a slow disk before it answers. */
const IMPORT_TIMEOUT_MS = 30 * 60_000;

export class MediaLibrary {
  items = $state.raw<MediaAsset[]>([]);
  loaded = $state(false);
  error = $state<string | null>(null);
  /** Names of the files being imported or uploaded now. */
  pending = $state<string[]>([]);

  constructor(readonly projectId: string) {}

  /** Load the list and follow the engine; returns the stop function. */
  start(): () => void {
    void this.refresh();
    return engineEvents.on((event) => this.apply(event));
  }

  readonly refresh = coalesce(async () => {
    try {
      this.items = (await engine.media(this.projectId)).media;
      this.error = null;
      this.loaded = true;
    } catch (e) {
      this.error = engineError(e);
    }
  });

  apply(event: EngineEvent): void {
    if (event.projectId !== this.projectId) return;
    if (event.type === 'media.updated') {
      this.items = upsertMedia(this.items, event.media as MediaAsset);
    } else if (event.type === 'media.removed') {
      this.items = this.items.filter((m) => m.id !== event.mediaId);
    } else if (event.type === 'project.subscribed') {
      void this.refresh();
    }
  }

  async importPath(path: string, name: string): Promise<void> {
    await this.#add(name, async () => {
      try {
        return await engine.importMedia(this.projectId, { path });
      } catch (e) {
        // A headless engine opens a path only through its approved import folder.
        if (!(e instanceof ScarletApiError) || e.status !== 403) throw e;
        return engine.importLocalMedia(
          this.projectId,
          path,
          AbortSignal.timeout(IMPORT_TIMEOUT_MS)
        );
      }
    });
  }

  /** One after another, so a slow link carries one file at a time. */
  async upload(files: readonly File[]): Promise<void> {
    for (const file of files)
      await this.#add(file.name, () => engine.uploadMedia(this.projectId, file, file.name));
  }

  async #add(name: string, send: () => Promise<{ media: MediaAsset }>): Promise<void> {
    this.pending = [...this.pending, name];
    try {
      const { media } = await send();
      // The answer is the file as it was when the engine took it; its events (ready, failed) can come first.
      if (!this.items.some((m) => m.id === media.id)) this.items = [...this.items, media];
    } catch (e) {
      toast.error(`${name}: ${engineError(e)}`);
    } finally {
      const at = this.pending.indexOf(name);
      this.pending = this.pending.toSpliced(at, 1);
    }
  }
}
