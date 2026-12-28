// The timeline's saves: an edit is shown at once and written in order, after the edits queued before it. The
// controller holds one and draws what it says.
import { applyOps, type ProposedOp, type Timeline, type TimelineOp } from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engineError } from '#lib/engine/errors.js';
import { MAIN_MIX } from '#lib/mixes/mixes.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { NOT_INSIDE, openedIn, setsWholeVideo, wrapped } from './compound';
import { saveOps, type SaveResult, type TimelineEngine } from './save';
import { changedUnder, unmoved } from './unmoved';

/** An edit as its ops, or as what makes them from a timeline. */
export type Edit = TimelineOp[] | ((timeline: Timeline) => TimelineOp[]);

const opsOf = (edit: Edit, timeline: Timeline): TimelineOp[] =>
  typeof edit === 'function' ? edit(timeline) : edit;

/** An edit shown and queued, not yet saved. */
interface Pending {
  edit: Edit;
  /** The mix it was made on. */
  mix: string;
  /** The definition of the compound clip it was made inside, if one was open. */
  inside?: string;
  /** False on a video where the ops no longer mean what they did. */
  holds?: (timeline: Timeline) => boolean;
}

export class SaveQueue {
  busy = $state(false);
  /** The saved timeline with the edits still on their way applied; null when there are none. */
  optimistic = $state.raw<Timeline | null>(null);
  /** Edits queued or saving, oldest first. */
  #pending: Pending[] = [];
  #tail: Promise<void> = Promise.resolve();
  #jobs = 0;
  readonly #session: EditorSession;
  readonly #engine: TimelineEngine;

  constructor(session: EditorSession, engine: TimelineEngine) {
    this.#session = session;
    this.#engine = engine;
  }

  /**
   * Queue an edit made on the timeline shown (`base`, which holds every edit still on its way): the video, or the
   * inside of the compound clip that is open, whose ops, `holds` and times are then the inside's. Returns the save, or
   * null when the ops are empty or do not apply, which is said here. `holds` is asked when their turn comes, false
   * when the ops no longer mean what they did, so nothing is saved (asked at once too, of the timeline shown). Ops
   * that name times get one by default: the video must still be laid out as `base` is now. A caller that aimed them
   * on an earlier timeline, or can tell better, passes its own. An edit given as what makes its ops is made again on
   * the timeline saved by then, so it brings nothing back of one before it that was refused.
   */
  edit(
    edit: Edit,
    description: string,
    aimed?: (timeline: Timeline) => boolean
  ): Promise<boolean> | null {
    const inside = this.#session.opened.at(-1)?.id;
    const video = this.optimistic ?? this.current();
    const base = openedIn(video, inside);
    if (!video || !base) return null;
    let ops: TimelineOp[];
    try {
      ops = opsOf(edit, base);
    } catch (e) {
      toast.error(engineError(e));
      return null;
    }
    if (!ops.length) return null;
    if (inside && ops.some(setsWholeVideo)) {
      toast.error(`${description}: not saved. ${NOT_INSIDE}`);
      return null;
    }
    const holds = aimed ?? unmoved(base, ops);
    // Aimed before a refusal and made after it.
    if (holds && !holds(base)) {
      toast.error(changedUnder(description));
      return null;
    }
    let result: Timeline;
    try {
      result = applyOps(video, wrapped(ops, inside));
    } catch (e) {
      toast.error(engineError(e, (id) => base.tracks.find((t) => t.id === id)?.name));
      return null;
    }
    const entry: Pending = { edit, holds, inside, mix: this.#mix() };
    this.#pending = [...this.#pending, entry];
    this.optimistic = result;
    const write = this.#onThisMix(description, () => {
      const saved = this.current();
      const head = openedIn(saved, inside);
      if (!saved || !head)
        return Promise.resolve({
          ok: false,
          message: `${description}: not saved, the ${inside ? 'compound clip' : 'timeline'} is gone.`,
        });
      // Made on the edits before it; when one of those was refused, check it still fits the video as saved.
      if (holds && !holds(head))
        return Promise.resolve({ ok: false, message: changedUnder(description) });
      let current: TimelineOp[];
      try {
        current = wrapped(opsOf(edit, head), inside);
        applyOps(saved, current);
      } catch (e) {
        return Promise.resolve({
          ok: false,
          message: `${description}: not saved. ${engineError(e)}`,
        });
      }
      // The edits before it left nothing for it to change.
      if (!current.length) return Promise.resolve({ ok: true });
      return saveOps(this.#engine, this.#session.projectId, saved.version, current, description);
    });
    return this.#enqueue(entry, write).then((r) => r.ok);
  }

  #mix(): string {
    return this.#session.project?.branch ?? MAIN_MIX;
  }

  /**
   * `write` for the mix open now, refused when another was opened before its turn: mixes share their clips' ids, so it
   * would change the wrong one.
   */
  #onThisMix(description: string, write: () => Promise<SaveResult>): () => Promise<SaveResult> {
    const mix = this.#mix();
    return async () =>
      mix === this.#mix()
        ? write()
        : { ok: false, message: `${description}: not done, another mix was opened before it.` };
  }

  /** A step of the history (undo or redo), after the edits queued before it, on the head they left. */
  run(description: string, write: () => Promise<SaveResult>): Promise<SaveResult> {
    return this.#enqueue(null, this.#onThisMix(description, write));
  }

  /**
   * Save steps the engine works out itself (`duckUnderSpeech`, `splitJoin`, `restoreCut`), after the edits before
   * them: nothing is shown before the answer, as this page does not apply them. `holds` is asked when their turn comes,
   * as `edit` asks it.
   */
  propose(
    steps: ProposedOp[],
    description: string,
    holds?: (timeline: Timeline) => boolean
  ): Promise<SaveResult> {
    if (!steps.length) return Promise.resolve({ ok: false, message: 'Nothing to save.' });
    if (this.#session.opened.length) {
      const message = `${description}: not saved. ${NOT_INSIDE}`;
      toast.error(message);
      return Promise.resolve({ ok: false, message });
    }
    const write = this.#onThisMix(description, () => {
      const head = this.current();
      if (!head)
        return Promise.resolve({
          ok: false,
          message: `${description}: not saved, the timeline is gone.`,
        });
      if (holds && !holds(head))
        return Promise.resolve({ ok: false, message: changedUnder(description) });
      return saveOps(this.#engine, this.#session.projectId, head.version, steps, description);
    });
    return this.#enqueue(null, write);
  }

  /**
   * Run `write`, a change of the video made elsewhere (a decision on the Review tab, another mix opened), in its turn:
   * after the edits before it, with those after it waiting. False when it threw, which is said here.
   */
  async inTurn(write: () => Promise<void>): Promise<boolean> {
    const { ok } = await this.#enqueue(null, async () => {
      await write();
      return { ok: true };
    });
    return ok;
  }

  /**
   * Run `write` after every save queued before it (as Scarlet's web app chains its saves: apps/web/src/lib/
   * pendingSaves.ts). Each runs on the video as the one before it left it, reads the result back and is its own undo
   * step. A refusal is said, never dropped.
   */
  #enqueue(entry: Pending | null, write: () => Promise<SaveResult>): Promise<SaveResult> {
    this.#jobs += 1;
    this.busy = true;
    const run = this.#tail.then(async () => {
      let result: SaveResult;
      try {
        result = await write();
      } catch (e) {
        result = { ok: false, message: engineError(e) };
      }
      if (!result.ok) toast.error(result.message);
      // A save that names its version waits for it to be read (usually by the read its own event started); any
      // other outcome reads the workspace again to show what is saved.
      if (result.ok && result.version) await this.#session.catchUp(result.version);
      else await this.#session.refresh();
      if (entry) this.#pending = this.#pending.filter((p) => p !== entry);
      this.optimistic = this.#replay();
      return result;
    });
    this.#tail = run.then(
      () => this.#settle(),
      () => this.#settle()
    );
    return run;
  }

  #settle(): void {
    this.#jobs -= 1;
    if (!this.#jobs) this.busy = false;
  }

  /** The saved timeline with the edits still on their way; one that no longer fits is left to its own turn to say so. */
  #replay(): Timeline | null {
    const head = this.current();
    const pending = this.#pending.filter((p) => p.mix === this.#mix());
    if (!head || !pending.length) return null;
    return pending.reduce((tl, { edit, holds, inside }) => {
      try {
        const base = openedIn(tl, inside);
        // One already doomed is not shown, so the next edit is not aimed at it.
        if (!base || (holds && !holds(base))) return tl;
        return applyOps(tl, wrapped(opsOf(edit, base), inside));
      } catch {
        return tl;
      }
    }, head);
  }

  /** The whole video, read from the session itself: the controller's `base` follows it only inside a reaction. */
  current(): Timeline | null {
    return ($state.snapshot(this.#session.timeline) ?? null) as Timeline | null;
  }
}
