// Shared state of one open project in the editor (contract file: every editor lane reads it; player-review owns it).
// The page creates one session and puts it in context; panels take it with `editorSession()`.
import { getContext, setContext } from 'svelte';
import type { MediaAsset, Project, Timeline } from '@scarlet/timeline';
import { coalesce } from '#lib/editor/coalesce.js';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { changesTimeline, upsertMedia } from '#lib/media/state.js';
import { compoundOn, insideTime, openedIn, outsideTime } from '#lib/timeline/compound.js';
import { SourceMonitorState } from './source.svelte.js';

const KEY = Symbol('editor-session');
// `project.subscribed` arrives after a reconnect: whatever changed while the socket was down is read again.
const RELOAD_ON = new Set(['project.updated', 'project.subscribed', 'media.removed']);

export interface TimeRange {
  start: number;
  end: number;
}

/** A compound clip opened: its definition, and the clip it was opened from. */
interface Opened {
  id: string;
  clipId: string;
}

export class EditorSession {
  readonly projectId: string;
  // Raw: each read replaces them whole and nothing changes them in place. A deep proxy would make every property of
  // every clip its own signal on first read, for each panel that walks the timeline.
  // https://svelte.dev/docs/svelte/$state#$state.raw
  project = $state.raw<Project | null>(null);
  /** The whole video, as saved. */
  timeline = $state.raw<Timeline | null>(null);
  /** The compound clips opened, each inside the one before it; none while the whole video shows. */
  opened = $state.raw<readonly Opened[]>([]);
  /**
   * What the player and the timeline show, and what the playhead, the range and the selection are about: the whole
   * video, or the inside of the compound clip opened last.
   */
  shown = $derived(openedIn(this.timeline, this.opened.at(-1)?.id));
  openedNames = $derived(
    this.opened.map(({ id }) => this.timeline?.compounds?.find((c) => c.id === id)?.name ?? '')
  );
  /** The engine confirmed frame-aligned playback windows. */
  playbackWindows = $state(false);
  error = $state<string | null>(null);
  /** Timeline seconds. The player writes it; others call `seek`. */
  playhead = $state(0);
  playing = $state(false);
  /** The player's shuttle speed, below zero in reverse. The player writes it. */
  shuttleRate = $state(1);
  selectedClipIds = $state<string[]>([]);
  /** A marked range on the timeline (in and out points), if any. */
  range = $state<TimeRange | null>(null);
  /** The side panel's open tab: chat, transcript, quick, clip, cameras or review. */
  panel = $state('chat');
  /** The media shown in the source monitor, if any. */
  sourceMediaId = $state<string | null>(null);
  /** The source monitor is beside the programme, not over it (a wide window). The player sets it. */
  sideBySide = $state(false);
  /** Of two monitors side by side, the source was pressed last, so it takes the transport keys and the marks. */
  sourceFocused = $state(false);
  /** The source monitor's own clock, in the shown file's seconds. */
  readonly source = new SourceMonitorState();

  #seekHandler: ((time: number) => void) | null = null;

  constructor(projectId: string) {
    this.projectId = projectId;
  }

  /** Load the workspace now and again whenever the project or its media changes. Returns the stop function. */
  start(): () => void {
    void this.refresh();
    const release = engineEvents.subscribe(this.projectId);
    const off = engineEvents.on((event) => {
      if (!this.#mine(event)) return;
      if (event.type === 'media.updated') this.#mediaUpdated(event.media as MediaAsset);
      else if (RELOAD_ON.has(event.type)) void this.refresh();
    });
    return () => {
      off();
      release();
    };
  }

  /** The read under way, if any. */
  #reading: Promise<void> | null = null;

  /** Read the workspace again. Calls made while a read runs share one follow-up read. */
  readonly refresh = coalesce(() => {
    const read = this.#read().finally(() => {
      if (this.#reading === read) this.#reading = null;
    });
    this.#reading = read;
    return read;
  });

  /**
   * Show `version`, which a save just made. The engine announces every save, and the read that announcement starts
   * usually lands before the save's own answer: that read is waited for instead of starting a second one of the whole
   * workspace. Read again only when it still is not there.
   */
  async catchUp(version: string): Promise<void> {
    if (this.timeline?.version === version) return;
    await this.#reading;
    if (this.timeline?.version !== version) await this.refresh();
  }

  async #read(): Promise<void> {
    try {
      const workspace = await engine.workspace(this.projectId);
      const project = workspace.project as Project;
      const sameMix = project.branch === this.project?.branch;
      this.project = project;
      this.timeline = (workspace.timeline as Timeline | null) ?? null;
      this.#keepOpen(sameMix);
      this.playbackWindows = workspace.playbackWindows === true;
      this.error = null;
    } catch (e) {
      this.error = engineError(e);
    }
  }

  /** Close what the video no longer has: an undo, the assistant's edit or another mix took it. */
  #keepOpen(sameMix: boolean): void {
    if (!this.opened.length) return;
    const has = ({ id }: Opened) => !!this.timeline?.compounds?.some((c) => c.id === id);
    const gone = sameMix ? this.opened.findIndex((o) => !has(o)) : 0;
    if (gone >= 0) this.closeCompound(gone);
  }

  /** Open the compound clip `clipId` of the timeline shown, at the moment under the playhead. False when it is none. */
  openCompound(clipId: string): boolean {
    const at = compoundOn(this.shown, clipId);
    if (!at) return false;
    this.#show([...this.opened, { id: at.compound.id, clipId }]);
    this.seek(insideTime(at.clip, this.playhead));
    return true;
  }

  /** Go back until `depth` compound clips are open, to the same moment, with the clip that was open selected. */
  closeCompound(depth = this.opened.length - 1): void {
    const left = this.opened[depth];
    if (!left) return;
    const time = this.#timeAt(depth);
    this.#show(this.opened.slice(0, depth));
    if (compoundOn(this.shown, left.clipId)) this.selectedClipIds = [left.clipId];
    this.seek(time);
  }

  #show(opened: readonly Opened[]): void {
    this.opened = opened;
    this.selectedClipIds = [];
    this.range = null;
  }

  /** The playhead on the clock of the timeline `depth` compound clips deep. */
  #timeAt(depth: number): number {
    return this.opened.reduceRight((time, { clipId }, level) => {
      const around = level < depth ? null : openedIn(this.timeline, this.opened[level - 1]?.id);
      return (around && outsideTime(around, clipId, time)) ?? time;
    }, this.playhead);
  }

  /** Where the editor is in the whole video, for what works on that: the assistant, quick edits and review. */
  get place() {
    const version = this.timeline?.version;
    return this.opened.length
      ? { version, playhead: this.#timeAt(0), range: null, clipIds: [this.opened[0].clipId] }
      : { version, playhead: this.playhead, range: this.range, clipIds: this.selectedClipIds };
  }

  /** `seek` to a time of the whole video, closing what is open. */
  seekVideo(time: number): void {
    if (this.opened.length) this.#show([]);
    this.seek(time);
  }

  /** The player registers how to seek; everyone else calls `seek`. */
  onSeek(handler: (time: number) => void): () => void {
    this.#seekHandler = handler;
    return () => {
      if (this.#seekHandler === handler) this.#seekHandler = null;
    };
  }

  seek(time: number): void {
    this.playhead = Math.max(0, time);
    this.#seekHandler?.(this.playhead);
  }

  /**
   * A file's update arrives many times while it is prepared. Progress is patched in place; the workspace is read again
   * only when the file changes what a clip reads from it (its length and sound come from the file).
   */
  #mediaUpdated(asset: MediaAsset): void {
    const project = this.project;
    if (
      !project ||
      changesTimeline(
        project.media.find((m) => m.id === asset.id),
        asset
      )
    ) {
      void this.refresh();
      return;
    }
    this.project = { ...project, media: upsertMedia(project.media, asset) };
  }

  #mine(event: { projectId?: string; project?: unknown }): boolean {
    const id = event.projectId ?? (event.project as { id?: string } | undefined)?.id;
    return id === this.projectId;
  }
}

export function provideEditorSession(session: EditorSession): EditorSession {
  return setContext(KEY, session);
}

export function editorSession(): EditorSession {
  return getContext<EditorSession>(KEY);
}
