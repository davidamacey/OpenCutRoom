// Word-level transcripts of the recordings on screen (contracts/scarlet.md §3.8), each read once per version of it.
import { SvelteMap } from 'svelte/reactivity';
import type { MediaAsset, Transcript } from '@scarlet/timeline';
import { engine, engineError } from '#lib/engine/client.js';

/** What changes when a recording's words do. */
const versionOf = (asset: MediaAsset) =>
  [asset.transcriptId, asset.lastTranscription?.completedAt, asset.wordFixes?.length].join(':');

export class TranscriptStore {
  readonly byMedia = new SvelteMap<string, Transcript>();
  readonly errors = new SvelteMap<string, string>();
  loading = $state(false);

  #read = new SvelteMap<string, string>();
  #wanted: MediaAsset[] = [];
  #running = false;

  /** Read the words of `assets` not read yet; one request at a time, the latest list winning. */
  async load(assets: readonly MediaAsset[]): Promise<void> {
    this.#wanted = assets.filter((a) => a.transcriptId && this.#read.get(a.id) !== versionOf(a));
    if (this.#running) return;
    this.#running = true;
    this.loading = this.#wanted.length > 0;
    for (let asset = this.#wanted.shift(); asset; asset = this.#wanted.shift()) {
      try {
        const transcript = await engine.transcript(asset.id, { granularity: 'word' });
        this.byMedia.set(asset.id, transcript);
        this.errors.delete(asset.id);
        // Words still being aligned move under the same id, so they are read again on the next change.
        if (!transcript.aligning) this.#read.set(asset.id, versionOf(asset));
      } catch (e) {
        this.errors.set(asset.id, engineError(e));
      }
    }
    this.#running = false;
    this.loading = false;
  }
}
