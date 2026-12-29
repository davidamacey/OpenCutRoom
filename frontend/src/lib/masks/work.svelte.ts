// The subject masks of one open editor: what the service can do, what is marked on each clip, what was found, and the
// follow that runs. The inspector and the monitor both show it. Nothing here changes the cut: a follow ends in a change
// to review.
import { SvelteMap } from 'svelte/reactivity';
import type { MediaClip } from '@scarlet/timeline';
import type {
  FollowDirection,
  FollowedSubject,
  MaskFrame,
  MaskPrompt,
  MaskQuality,
  MaskStatus,
  MaskUse,
} from '#lib/api/generated/types.gen.js';
import { errorMessage } from '#lib/api/http.js';
import { JobFollower } from '#lib/api/jobFollower.svelte.js';
import type { EditorSession, TimeRange } from '#lib/editor/session.svelte.js';
import { findMask, followed, followMask, maskStatus, type Followed } from './api';
import { markedTimes, promptAt, subjectsAt, withoutTime, withPrompt } from './marks';
import { fileRange, MICROS, type FileRange } from './time';

/** The answer for one marked frame. */
export type Found =
  { state: 'asking' } | { state: 'found'; frame: MaskFrame } | { state: 'failed'; error: string };

/** What the monitor shows of a mask. */
export type MaskView = 'picture' | 'tint' | 'matte';

/** The marks on one clip and what came of them. They hold for the file they were made on. */
export class ClipMasking {
  readonly mediaId: string;
  marks = $state.raw<FollowedSubject[]>([]);
  /** The number of the subject the next mark is for. */
  subject = $state(1);
  direction = $state<FollowDirection>('both');
  quality = $state<MaskQuality>('better');
  use = $state<MaskUse>('cutout');
  /** Follow only through the range marked on the timeline. */
  ranged = $state(false);
  /** By the time of the marked frame. */
  readonly found = new SvelteMap<number, Found>();
  readonly run = new JobFollower();
  /** What the last follow that came to its end made. */
  result = $state.raw<Followed | null>(null);

  readonly #projectId: string;
  #asking: { timeUs: number; controller: AbortController } | null = null;

  constructor(projectId: string, mediaId: string) {
    this.#projectId = projectId;
    this.mediaId = mediaId;
  }

  prompt(timeUs: number): MaskPrompt {
    return promptAt(this.marks, this.subject, timeUs);
  }

  /** Change what is marked for the current subject on one frame; `ask` then looks for it there. */
  mark(timeUs: number, change: (prompt: MaskPrompt) => MaskPrompt, ask: boolean): void {
    this.marks = withPrompt(this.marks, this.subject, timeUs, change(this.prompt(timeUs)));
    this.found.delete(timeUs);
    if (ask) void this.ask(timeUs);
  }

  forget(timeUs: number): void {
    if (this.#asking?.timeUs === timeUs) this.#drop();
    this.marks = withoutTime(this.marks, timeUs);
    this.found.delete(timeUs);
  }

  startOver(): void {
    this.#drop();
    this.marks = [];
    this.subject = 1;
    this.found.clear();
  }

  /** Find every marked subject in one frame. A newer question takes the place of one still open. */
  async ask(timeUs: number): Promise<void> {
    this.#drop();
    const subjects = subjectsAt(this.marks, timeUs);
    if (!subjects.length) return;
    const asking = { timeUs, controller: new AbortController() };
    this.#asking = asking;
    this.found.set(timeUs, { state: 'asking' });
    let answer: Found;
    try {
      const body = { media_id: this.mediaId, time_us: timeUs, subjects };
      const frame = await findMask(this.#projectId, body, asking.controller.signal);
      answer = { state: 'found', frame };
    } catch (e) {
      answer = { state: 'failed', error: errorMessage(e) };
    }
    if (this.#asking !== asking) return;
    this.#asking = null;
    this.found.set(timeUs, answer);
  }

  #drop(): void {
    if (!this.#asking) return;
    this.#asking.controller.abort();
    this.found.delete(this.#asking.timeUs);
    this.#asking = null;
  }

  /** What to send as the range: nothing for the whole clip, whose handles the server adds. */
  #range(clip: MediaClip, marked: TimeRange | null): FileRange | null {
    return this.ranged && marked ? fileRange(clip, marked) : null;
  }

  /** Why it cannot be followed yet, in a sentence; null when it can. */
  problem(clip: MediaClip, marked: TimeRange | null, mostUs: number): string | null {
    const times = markedTimes(this.marks);
    if (!times.length) return 'Mark the subject on the picture first.';
    const range = this.ranged ? this.#range(clip, marked) : fileRange(clip);
    if (this.ranged && !range) {
      return 'No range is marked over this clip. Put the playhead in the clip and mark one with I and O.';
    }
    if (range && range.end_us - range.start_us > mostUs) {
      const long = Math.ceil((range.end_us - range.start_us) / MICROS);
      return `This is ${long} seconds of the file, and at most ${Math.floor(mostUs / MICROS)} can be followed at once. Mark a shorter range with I and O.`;
    }
    if (this.ranged && times.some((t) => t < range!.start_us || t >= range!.end_us)) {
      return 'A mark lies outside the marked range. Remove it, or mark a longer range.';
    }
    return null;
  }

  /** Follow the marked subjects through the clip; true when the change waits for review. */
  async follow(
    clip: MediaClip,
    session: EditorSession,
    { use, quality }: { use: MaskUse; quality: MaskQuality }
  ): Promise<boolean> {
    if (this.run.active) return false;
    const body = {
      clip_id: clip.id,
      branch: session.project?.branch,
      ...this.#range(clip, session.range),
      direction: this.direction,
      quality,
      use,
      subjects: this.marks,
    };
    const result = followed(await this.run.run(() => followMask(session.projectId, body)));
    if (result) this.result = result;
    return result !== null;
  }

  /** The page is done with this clip; a follow goes on at the server and still ends in Review. */
  dispose(): void {
    this.#asking?.controller.abort();
    this.#asking = null;
    this.run.stop();
  }
}

export class MaskWork {
  status = $state.raw<MaskStatus | null>(null);
  /** Why the server could not be asked. */
  error = $state<string | null>(null);
  /** The clip the inspector shows, whose mask the monitor shows. */
  clipId = $state<string | null>(null);
  /** Clicks on the monitor mark the subject. */
  picking = $state(false);
  /** A click keeps what is under it; Shift does the other. */
  keep = $state(true);
  view = $state<MaskView>('picture');

  readonly #projectId: string;
  readonly #clips: Record<string, ClipMasking> = {};
  #checking = false;

  constructor(projectId: string) {
    this.#projectId = projectId;
  }

  async check(): Promise<void> {
    if (this.#checking) return;
    this.#checking = true;
    this.error = null;
    try {
      this.status = await maskStatus();
    } catch (e) {
      this.status = null;
      this.error = errorMessage(e);
    } finally {
      this.#checking = false;
    }
  }

  /** The marks on a clip; new ones once it plays another file. */
  of(clip: MediaClip): ClipMasking {
    const kept = this.#clips[clip.id];
    if (kept?.mediaId === clip.mediaId) return kept;
    kept?.dispose();
    const made = new ClipMasking(this.#projectId, clip.mediaId);
    this.#clips[clip.id] = made;
    return made;
  }

  /** The inspector shows this clip; returns what to call when it no longer does. A follow goes on meanwhile. */
  show(clipId: string): () => void {
    this.clipId = clipId;
    return () => {
      if (this.clipId !== clipId) return;
      this.clipId = null;
      this.picking = false;
      this.view = 'picture';
    };
  }

  pick(on: boolean): void {
    this.picking = on;
    this.keep = true;
    if (on && this.view === 'picture') this.view = 'tint';
  }

  dispose(): void {
    for (const clip of Object.values(this.#clips)) clip.dispose();
  }
}

const open = new WeakMap<EditorSession, MaskWork>();

/** The one `MaskWork` of an editor session. */
export function maskWork(session: EditorSession): MaskWork {
  let work = open.get(session);
  if (!work) open.set(session, (work = new MaskWork(session.projectId)));
  return work;
}
