// Shared state of one open project in the editor (contract file: every editor lane reads it; player-review owns it).
// The page creates one session and puts it in context; panels take it with `editorSession()`.
import { getContext, setContext } from 'svelte';
import type { MediaAsset, Project, Timeline } from '@scarlet/timeline';
import { coalesce } from '#lib/editor/coalesce.js';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { changesTimeline, upsertMedia } from '#lib/media/state.js';
import { SourceMonitorState } from './source.svelte.js';

const KEY = Symbol('editor-session');
// `project.subscribed` arrives after a reconnect: whatever changed while the socket was down is read again.
const RELOAD_ON = new Set(['project.updated', 'project.subscribed', 'media.removed']);

export interface TimeRange {
  start: number;
  end: number;
}

export class EditorSession {
  readonly projectId: string;
  // Raw: each read replaces them whole and nothing changes them in place. A deep proxy would make every property of
  // every clip its own signal on first read, for each panel that walks the timeline.
  // https://svelte.dev/docs/svelte/$state#$state.raw
  project = $state.raw<Project | null>(null);
  timeline = $state.raw<Timeline | null>(null);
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
      this.project = workspace.project as Project;
      this.timeline = (workspace.timeline as Timeline | null) ?? null;
      this.playbackWindows = workspace.playbackWindows === true;
      this.error = null;
    } catch (e) {
      this.error = engineError(e);
    }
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
