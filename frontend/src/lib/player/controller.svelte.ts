// The transport of the main player: one cut stream on the working version, the J/K/L shuttle, and the session's
// playhead in both directions. A new version while it plays is patched into the running stream where it can be.
import { untrack } from 'svelte';
import {
  splitOpenedVersion,
  timelineDuration,
  type Project,
  type Timeline,
} from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engineError } from '#lib/engine/client.js';
import { applyLiveEdit, needsReopen, type LiveEdit } from '#lib/player/liveUpdate.js';
import { shuttle, STOPPED, type Shuttle } from '#lib/player/shuttle.js';
import { openVersionStream } from '#lib/player/stream.js';
import type { CutStreamSession } from '#lib/scarlet/cutStream.js';

/** How often reverse play steps back. A media element can't play backwards. */
const REVERSE_STEP_MS = 200;
/** How far the element may be from the playhead before Play moves it there: a few frames. */
const LANDED_WITHIN = 0.25;

/** What a stream can't follow in place: another project or mix, a new picture format or sound rate. */
function formatKey(project: Project, windows: boolean): string {
  const { fps, width, height, sampleRate } = project.settings;
  return `${project.id}/${project.branch ?? ''}/${fps}/${width}x${height}/${sampleRate}/${windows}`;
}

export class PlayerController {
  playing = $state(false);
  shuttle = $state<Shuttle>(STOPPED);
  error = $state<string | null>(null);
  duration = $state(0);
  /** The element holds a decoded frame at the playhead; without one the monitor shows the engine's still. */
  picture = $state(false);
  /** Play was asked for and the picture isn't moving yet: the engine is still rendering that stretch. */
  waiting = $state(false);

  readonly #session: EditorSession;
  #video: HTMLVideoElement | null = null;
  #stream: CutStreamSession | null = null;
  /** The version and format the open stream plays. */
  #shown: Timeline | null = null;
  #format = '';
  #live: LiveEdit | null = null;
  #frame = 0;
  #reverse: ReturnType<typeof setInterval> | undefined;

  constructor(session: EditorSession) {
    this.#session = session;
  }

  get fps(): number {
    return this.#session.project?.settings.fps ?? 30;
  }

  /** Drive this element; returns the detach function. */
  attach(video: HTMLVideoElement): () => void {
    this.#video = video;
    const started = () => {
      this.#playing(true);
      this.#follow();
    };
    const stopped = () => {
      cancelAnimationFrame(this.#frame);
      this.#playing(this.shuttle.direction < 0);
      if (this.shuttle.direction > 0) this.shuttle = STOPPED;
      // Scarlet reopens a clean stream once playback stops after a live edit that left the clock shifted.
      queueMicrotask(() => {
        if (video.paused && this.shuttle.direction === 0 && this.#stale()) this.load();
      });
    };
    const moved = () => this.#sync();
    // HAVE_CURRENT_DATA: a frame at the current position. A seek into an unbuffered stretch drops below it.
    const framed = () => (this.picture = video.readyState >= 2);
    const moving = () => {
      framed();
      this.waiting = false;
    };
    const stalled = () => {
      framed();
      if (!video.paused) this.waiting = true;
    };
    const framing = ['loadeddata', 'seeking', 'seeked', 'canplay', 'emptied'] as const;
    video.addEventListener('play', started);
    video.addEventListener('pause', stopped);
    video.addEventListener('timeupdate', moved);
    video.addEventListener('playing', moving);
    video.addEventListener('waiting', stalled);
    for (const name of framing) video.addEventListener(name, framed);
    const unseek = this.#session.onSeek((time) => {
      if (this.#stale(time) || (this.#stream && this.#switched(this.#session.shown)))
        return this.load();
      this.#stream?.seek(time);
      if (!video.paused) this.#land();
    });
    return () => {
      video.removeEventListener('play', started);
      video.removeEventListener('pause', stopped);
      video.removeEventListener('timeupdate', moved);
      video.removeEventListener('playing', moving);
      video.removeEventListener('waiting', stalled);
      for (const name of framing) video.removeEventListener(name, framed);
      unseek();
      this.dispose();
      this.#video = null;
    };
  }

  /**
   * Follow the session's working version: nothing if the stream already plays it, an in-place update while it plays
   * when the edit leaves the moment on screen alone, and a fresh stream otherwise.
   */
  refresh(): void {
    if (!this.#video) return;
    const { project, timeline, windows } = untrack(() => ({
      project: this.#session.project,
      timeline: this.#session.shown,
      windows: this.#session.playbackWindows,
    }));
    const stream = this.#stream;
    const shown = this.#shown;
    const same = shown && timeline && !this.#switched(timeline);
    if (project && same && stream && formatKey(project, windows) === this.#format) {
      if (shown.version === timeline.version) return;
      const next = $state.snapshot(timeline) as Timeline;
      const applied = applyLiveEdit({
        stream,
        video: this.#video,
        project: $state.snapshot(project) as Project,
        shown,
        next,
        live: this.#live,
        windows,
        rate: untrack(() => (this.shuttle.direction > 0 ? this.shuttle.rate : 1)),
      });
      if (applied) {
        this.#shown = next;
        this.#live = applied.live;
        this.duration = applied.duration;
        return;
      }
    }
    this.load();
  }

  /** (Re)open the working version where the playhead is, playing on if it was playing. */
  load(): void {
    const video = this.#video;
    if (!video) return;
    // In reverse the step timer plays on by itself; play() would turn it forward.
    const resume = untrack(() => this.playing && this.shuttle.direction >= 0);
    this.#close();
    this.error = null;
    const { project, timeline, playbackWindows, playhead } = untrack(() => ({
      project: this.#session.project,
      timeline: this.#session.shown,
      playbackWindows: this.#session.playbackWindows,
      playhead: this.#session.playhead,
    }));
    this.duration = timeline ? timelineDuration(timeline) : 0;
    if (!project || !timeline || !this.duration) return;
    this.#shown = $state.snapshot(timeline) as Timeline;
    this.#format = formatKey(project, playbackWindows);
    const start = Math.min(playhead, Math.max(0, this.duration - 1 / project.settings.fps));
    this.#session.playhead = start;
    try {
      this.#stream = openVersionStream(video, {
        project,
        timeline,
        start,
        windows: playbackWindows,
        fail: (error) => (this.error = engineError(error)),
      });
    } catch (error) {
      this.error = engineError(error);
      return;
    }
    if (resume) this.play();
  }

  play(): void {
    const video = this.#video;
    if (!video || !this.#stream) return;
    this.#stopReverse();
    if (this.shuttle.direction !== 1) this.shuttle = { direction: 1, rate: 1 };
    video.playbackRate = this.shuttle.rate;
    if (this.#session.playhead >= this.duration - 1 / this.fps) this.seek(0);
    this.#land();
    if (video.readyState < 3) this.waiting = true;
    // A refused play (no gesture yet, or a newer load) leaves the element paused; the button still says Play.
    video.play().catch(() => {
      this.shuttle = STOPPED;
      this.waiting = false;
    });
  }

  pause(): void {
    this.#stopReverse();
    this.waiting = false;
    this.shuttle = STOPPED;
    this.#playing(false);
    this.#video?.pause();
  }

  toggle(): void {
    if (this.playing) this.pause();
    else this.play();
  }

  press(key: 'j' | 'k' | 'l'): void {
    const next = shuttle(this.shuttle, key);
    if (next.direction === 0) return this.pause();
    if (next.direction > 0) {
      this.shuttle = next;
      return this.play();
    }
    this.pause();
    this.shuttle = next;
    this.#playing(true);
    this.#reverse = setInterval(() => {
      const time = this.#session.playhead - (REVERSE_STEP_MS / 1000) * next.rate;
      this.seek(time);
      if (time <= 0) this.pause();
    }, REVERSE_STEP_MS);
  }

  seek(time: number): void {
    this.#session.seek(Math.min(time, this.duration));
  }

  /** Pause and move by whole frames. */
  step(frames: number): void {
    this.pause();
    this.seek((Math.round(this.#session.playhead * this.fps) + frames) / this.fps);
  }

  dispose(): void {
    this.pause();
    this.#close();
  }

  #close(): void {
    cancelAnimationFrame(this.#frame);
    this.picture = false;
    this.#stream?.dispose();
    this.#stream = null;
    this.#shown = null;
    this.#live = null;
  }

  /** A pause (no target) or a seek to `target` after live edits needs a clean stream. */
  #stale(target?: number): boolean {
    return !!this.#stream && !!this.#live && needsReopen(this.#stream, this.#live, target);
  }

  /** Another timeline altogether than the one playing: a compound clip was opened or closed. */
  #switched(timeline: Timeline | null): boolean {
    const inside = (t: Timeline | null) => t && splitOpenedVersion(t.version).compoundId;
    return inside(this.#shown) !== inside(timeline);
  }

  #playing(value: boolean): void {
    this.playing = value;
    this.#session.playing = value;
  }

  #stopReverse(): void {
    clearInterval(this.#reverse);
    this.#reverse = undefined;
  }

  /**
   * The stream moves the element to a sought place only once that stretch is rendered, and until then the element
   * would play the old place, picture and sound. Move it now: it waits there while the engine renders.
   */
  #land(): void {
    const video = this.#video;
    if (!video || !this.#stream) return;
    const at = Math.max(0, this.#session.playhead - (this.#stream.clockShift?.() ?? 0));
    if (Math.abs(video.currentTime - at) > LANDED_WITHIN) video.currentTime = at;
  }

  #sync(): void {
    if (this.#stream && this.shuttle.direction >= 0)
      this.#session.playhead = this.#stream.sourceTime();
  }

  /** The element reports its time a few times a second; a playhead needs every frame. */
  #follow(): void {
    cancelAnimationFrame(this.#frame);
    const tick = () => {
      this.#sync();
      this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }
}
