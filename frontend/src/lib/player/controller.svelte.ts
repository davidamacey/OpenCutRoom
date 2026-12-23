// The transport of the main player: one cut stream on the working version, the J/K/L shuttle, and the session's
// playhead in both directions.
import { untrack } from 'svelte';
import { timelineDuration } from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engineError } from '#lib/engine/client.js';
import { shuttle, STOPPED, type Shuttle } from '#lib/player/shuttle.js';
import { openVersionStream } from '#lib/player/stream.js';
import type { CutStreamSession } from '#lib/scarlet/cutStream.js';

/** How often reverse play steps back. A media element can't play backwards. */
const REVERSE_STEP_MS = 200;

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
    const unseek = this.#session.onSeek((time) => this.#stream?.seek(time));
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

  /** (Re)open the working version where the playhead is, playing on if it was playing. */
  load(): void {
    const video = this.#video;
    if (!video) return;
    const resume = untrack(() => this.playing);
    this.#close();
    this.error = null;
    const { project, timeline, playbackWindows, playhead } = untrack(() => ({
      project: this.#session.project,
      timeline: this.#session.timeline,
      playbackWindows: this.#session.playbackWindows,
      playhead: this.#session.playhead,
    }));
    this.duration = timeline ? timelineDuration(timeline) : 0;
    if (!project || !timeline || !this.duration) return;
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
  }

  #playing(value: boolean): void {
    this.playing = value;
    this.#session.playing = value;
  }

  #stopReverse(): void {
    clearInterval(this.#reverse);
    this.#reverse = undefined;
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
