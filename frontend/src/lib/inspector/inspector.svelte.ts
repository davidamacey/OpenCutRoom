// The inspector's state. Edits go through the timeline's own queue at once, each built on the timeline shown, which
// holds the ones still saving.
import { SvelteMap } from 'svelte/reactivity';
import type { ScarletClient, TransitionPack, SavedLut } from '@scarlet/shared';
import { clipEnd, type ProposedOp } from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engineError } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
import type {
  ControllerEngine,
  Edit,
  TimelineController,
} from '#lib/timeline/controller.svelte.js';
import { needsRecording, NOT_INSIDE } from '#lib/timeline/compound.js';
import type { SaveResult } from '#lib/timeline/save.js';
import { askColorMatch } from './colorMatch';
import { clamp, RANGES } from './numbers';
import { muteOps, volumeOps } from './ops';
import {
  lookClip,
  mediaClip,
  selectedLooks,
  targetClip,
  type LookClip,
  type Placed,
  type Section,
} from './targets';

export type InspectorEngine = ControllerEngine &
  Pick<ScarletClient, 'luts' | 'importLut' | 'transitions' | 'hosts' | 'createTask'>;

export class Inspector {
  /** The clip chosen among several selected; each section falls back to the one it fits. */
  picked = $state<string | null>(null);
  luts = $state.raw<SavedLut[]>([]);
  packs = $state.raw<TransitionPack[]>([]);
  ducking = $state(false);
  readonly #errors = new SvelteMap<string, string>();
  /** The level each clip had before it went silent, since the engine keeps a mute as a level of 0. */
  readonly #levels = new SvelteMap<string, number>();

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
    this.timeline.base ? selectedLooks(this.timeline.base, this.session.selectedClipIds) : []
  );

  /** Only a picture's settings can be an adjustment clip's. */
  target(section: 'picture'): Placed<LookClip> | null;
  target(section: 'sound' | 'transition'): Placed | null;
  target(section: Section): Placed<LookClip> | null {
    return targetClip(this.selected, section, this.timeline.media, this.picked);
  }

  /** Why the tools that work on one recording of the whole video can't take this clip; null when they can. */
  noTools(clip: LookClip): string | null {
    return needsRecording(clip, !!this.session.opened.length);
  }

  /** The playhead in a clip's own seconds, or null while it is elsewhere. */
  localTime(clipId: string): number | null {
    const found = this.timeline.base && lookClip(this.timeline.base, clipId);
    if (!found) return null;
    const { clip } = found;
    const time = this.session.playhead - clip.timelineIn;
    if (time < -1e-6 || this.session.playhead > clipEnd(clip) + 1e-6) return null;
    return Math.round(Math.max(0, time) * 1000) / 1000;
  }

  /** Show what `edit` makes of the timeline now, and save it in its turn. */
  apply(edit: Edit, description: string): Promise<boolean> {
    return this.timeline.commit(edit, description);
  }

  #keepLevel(clipId: string): void {
    const volume = this.timeline.base && mediaClip(this.timeline.base, clipId)?.clip.volume;
    if (volume) this.#levels.set(clipId, volume);
  }

  setVolume(clipId: string, db: number): Promise<boolean> {
    this.#keepLevel(clipId);
    return this.apply((t) => volumeOps(t, clipId, db), 'Set volume');
  }

  /** Mute a clip, or give it the level it had before. One muted before the page was opened comes back at 0 dB. */
  async mute(clipId: string, muted: boolean): Promise<void> {
    if (muted) this.#keepLevel(clipId);
    const level = this.#levels.get(clipId);
    const saved = await this.apply(
      (t) => muteOps(t, clipId, muted, level),
      muted ? 'Mute' : 'Unmute'
    );
    if (saved && !muted && level === undefined)
      toast.info('The level from before the mute is not known here, so the clip plays at 0 dB.');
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

  /** Save steps the engine works out (`duckUnderSpeech`, `splitJoin`), after the edits before them. */
  propose(steps: ProposedOp[], description: string): Promise<SaveResult> {
    return this.timeline.propose(steps, description);
  }

  /**
   * Dip the clip under the speech of every other recording in the cut. The engine reads the transcripts and makes the
   * level keys (`duckUnderSpeech`, engine patches), with its own fades.
   */
  async duck(clipId: string, depthDb: number): Promise<void> {
    if (this.ducking || !this.timeline.base || !mediaClip(this.timeline.base, clipId)) return;
    this.ducking = true;
    try {
      const step = {
        op: 'duckUnderSpeech' as const,
        clipId,
        depthDb: clamp(depthDb, RANGES.duckDb),
      };
      const result = await this.propose([step], 'Duck under speech');
      if (!result.ok) return;
      const dip = result.steps?.musicDips?.find((d) => d.clipId === clipId);
      if (!dip?.dips.length)
        toast.info('No transcribed speech plays over this clip, so nothing was ducked.');
      else if (dip.speechNotUnder?.length) {
        toast.info(
          'Some speech is still at full level over it: the clip is too short to dip there.'
        );
      }
    } finally {
      this.ducking = false;
    }
  }

  async matchColor(target: string, reference: string): Promise<void> {
    const { project, playhead } = this.session;
    if (this.session.opened.length) return void toast.info(NOT_INSIDE);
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
