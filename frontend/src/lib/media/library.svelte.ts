// The media of one project, kept current from the engine's events, and the two ways in: a path on the server, or an
// upload.
import { ScarletApiError } from '@scarlet/shared';
import { MediaFolderPath, type MediaAsset } from '@scarlet/timeline';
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
  /** Files set aside: out of the project's list, still on disk. */
  removed = $state.raw<{ id: string; name: string }[]>([]);
  /** Names of the files being imported or uploaded now. */
  pending = $state<string[]>([]);

  constructor(readonly projectId: string) {}

  /** Load the lists and follow the engine; returns the stop function. */
  start(): () => void {
    void this.refresh();
    void this.loadRemoved();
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

  async loadRemoved(): Promise<void> {
    try {
      this.removed = (await engine.removedMedia(this.projectId)).files;
    } catch (e) {
      toast.error(engineError(e));
    }
  }

  /** `null` takes the file out of every folder. */
  async move(asset: MediaAsset, folder: string | null): Promise<void> {
    await this.#organize(asset.name, async () => {
      const { media } = await engine.organizeMedia(this.projectId, asset.id, {
        action: 'move',
        folder,
      });
      if (media) this.items = upsertMedia(this.items, media);
    });
  }

  async setAside(asset: MediaAsset): Promise<void> {
    await this.#organize(asset.name, async () => {
      await engine.organizeMedia(this.projectId, asset.id, { action: 'remove', name: asset.name });
      this.items = this.items.filter((m) => m.id !== asset.id);
      await this.loadRemoved();
    });
  }

  async restore(id: string): Promise<void> {
    const name = this.removed.find((file) => file.id === id)?.name ?? 'File';
    await this.#organize(name, async () => {
      const { media } = await engine.organizeMedia(this.projectId, id, { action: 'restore' });
      if (media) this.items = upsertMedia(this.items, media);
      this.removed = this.removed.filter((file) => file.id !== id);
    });
  }

  /** A folder of its own, without a file in it. The engine removes only an empty one. */
  async folder(action: 'create' | 'remove', folder: string): Promise<boolean> {
    if (!MediaFolderPath.safeParse(folder).success) {
      toast.error('Use a short folder name without special path characters.');
      return false;
    }
    let done = false;
    await this.#organize(folder, async () => {
      await engine.updateProject(this.projectId, { mediaFolder: { action, folder } });
      done = true;
    });
    return done;
  }

  async #organize(name: string, change: () => Promise<void>): Promise<void> {
    try {
      await change();
    } catch (e) {
      toast.error(`${name}: ${engineError(e)}`);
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
