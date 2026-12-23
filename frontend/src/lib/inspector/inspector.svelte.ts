// The inspector's state. Edits go through the timeline's own commit (check, save, refresh), one after another, each
// built on the timeline the one before it left.
import { SvelteMap } from 'svelte/reactivity';
import type { ScarletClient, TransitionPack, SavedLut } from '@scarlet/shared';
import { clipEnd, type Timeline, type TimelineOp } from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engineError } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
import type { ControllerEngine, TimelineController } from '#lib/timeline/controller.svelte.js';
import { TranscriptStore } from '#lib/transcript/transcriptStore.svelte.js';
import { speechAssets } from '#lib/transcript/transcriptMap.js';
import { askColorMatch } from './colorMatch';
import { duckOps, speechRanges } from './duck';
import { mediaClip, selectedMedia, targetClip, type Section } from './targets';

export type InspectorEngine = ControllerEngine &
  Pick<ScarletClient, 'luts' | 'importLut' | 'transitions' | 'hosts' | 'createTask'>;

export class Inspector {
  /** The clip chosen among several selected; each section falls back to the one it fits. */
  picked = $state<string | null>(null);
  luts = $state.raw<SavedLut[]>([]);
  packs = $state.raw<TransitionPack[]>([]);
  ducking = $state(false);
  readonly #errors = new SvelteMap<string, string>();
  readonly #transcripts = new TranscriptStore();
  #queue: Promise<unknown> = Promise.resolve();

  readonly session: EditorSession;
  readonly timeline: TimelineController;
  readonly #engine: InspectorEngine;

  /** `timeline` is the editor's one controller, shared with the timeline panel. */
  constructor(session: EditorSession, timeline: TimelineController, engine: InspectorEngine) {
    this.session = session;
    this.#engine = engine;
    this.timeline = timeline;
  }

  selected = $derived.by(() =>
    this.timeline.base ? selectedMedia(this.timeline.base, this.session.selectedClipIds) : []
  );

  target(section: Section) {
    return targetClip(this.selected, section, this.timeline.media, this.picked);
  }

  /** The playhead in a clip's own seconds, or null while it is elsewhere. */
  localTime(clipId: string): number | null {
    const found = this.timeline.base && mediaClip(this.timeline.base, clipId);
    if (!found) return null;
    const { clip } = found;
    const time = this.session.playhead - clip.timelineIn;
    if (time < -1e-6 || this.session.playhead > clipEnd(clip) + 1e-6) return null;
    return Math.round(Math.max(0, time) * 1000) / 1000;
  }

  /** Save what `build` makes of the timeline as it is when the edit's turn comes. */
  apply(build: (timeline: Timeline) => TimelineOp[], description: string): Promise<boolean> {
    const run = this.#queue.then(async () => {
      const base = this.timeline.base;
      if (!base) return false;
      let ops: TimelineOp[];
      try {
        ops = build(base);
      } catch (e) {
        toast.error(engineError(e));
        return false;
      }
      return this.timeline.commit(ops, description);
    });
    this.#queue = run.catch(() => {});
    return run;
  }

  async loadLibrary(): Promise<void> {
    await Promise.all([
      this.#read('LUTs', async () => (this.luts = (await this.#engine.luts()).luts)),
      this.#read(
        'transition packs',
        async () => (this.packs = (await this.#engine.transitions()).packs)
      ),
    ]);
  }

  get libraryError(): string | null {
    return [...this.#errors.values()][0] ?? null;
  }

  async #read(what: string, read: () => Promise<unknown>): Promise<void> {
    try {
      await read();
      this.#errors.delete(what);
    } catch (e) {
      this.#errors.set(what, `The ${what} could not be read. ${engineError(e)}`);
    }
  }

  async importLut(file: File): Promise<void> {
    try {
      const { lut } = await this.#engine.importLut(file);
      this.luts = [lut, ...this.luts.filter((l) => l.id !== lut.id)];
      toast.success(`Added ${lut.name}`);
    } catch (e) {
      toast.error(engineError(e));
    }
  }

  /** Dip the clip under the speech of every other recording in the cut. */
  async duck(clipId: string, depthDb: number): Promise<void> {
    const base = this.timeline.base;
    const found = base && mediaClip(base, clipId);
    if (!found || this.ducking) return;
    this.ducking = true;
    try {
      const assets = speechAssets(base, this.session.project?.media ?? []).filter(
        (a) => a.id !== found.clip.mediaId
      );
      await this.#transcripts.load(assets);
      const transcripts = assets.flatMap((a) => this.#transcripts.byMedia.get(a.id) ?? []);
      const missing = assets.length - transcripts.length;
      let heard = true;
      await this.apply((timeline) => {
        const speech = speechRanges(timeline, transcripts, found.clip.mediaId);
        const ops = duckOps(timeline, clipId, speech, depthDb);
        heard = ops !== null;
        return ops ?? [];
      }, 'Duck under speech');
      const unread = missing
        ? ` ${missing} of ${assets.length} recordings have no transcript yet.`
        : '';
      if (!heard) toast.info(`No speech to duck under was found over this clip.${unread}`);
      else if (unread) toast.info(`Ducked under the speech that is transcribed.${unread}`);
    } finally {
      this.ducking = false;
    }
  }

  async matchColor(target: string, reference: string): Promise<void> {
    const { project, playhead } = this.session;
    try {
      await askColorMatch(
        this.#engine,
        this.session.projectId,
        project?.chatModel,
        { target, reference },
        // The marked range is about the cut, not about these two clips' colour.
        { version: this.timeline.base?.version, playhead, range: null, clipIds: [] }
      );
      toast.success('Asked the assistant to match the colour. Follow it in the chat.');
    } catch (e) {
      toast.error(engineError(e));
    }
  }
}
