// The review of one open project: Scarlet's edit rows, the decisions on them, and the Before/After being played.
// An applied edit is kept or put back; a change that is still waiting is approved or rejected.
import { getContext, setContext } from 'svelte';
import type { EditActionRequest, WorkspaceEditItem } from '@scarlet/shared';
import type { Change, TimeRange, Timeline } from '@scarlet/timeline';
import { requestRun } from '#lib/chat/agentChoices.js';
import { coalesce } from '#lib/editor/coalesce.js';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { compareRange, compareVersions, needsChange, type Side } from '#lib/review/compare.js';
import { itemKey, outcomeMessage, type ReviewTab } from '#lib/review/items.js';
import { toast } from '#lib/stores/toast.svelte.js';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';

const KEY = Symbol('review');
/** The most rows the engine lists at once. */
const MOST_ROWS = 500;
const EVENTS = new Set(['change.updated', 'task.updated', 'project.updated', 'project.subscribed']);

export interface Comparison {
  item: WorkspaceEditItem;
  side: Side;
  timeline: Timeline;
  range: TimeRange;
}

export class ReviewState {
  items = $state.raw<WorkspaceEditItem[]>([]);
  /** Rows in the project's list, which can be more than were read. */
  total = $state(0);
  loaded = $state(false);
  error = $state<string | null>(null);
  tab = $state<ReviewTab>('needs_review');
  /** The row whose decision is being sent. */
  busy = $state<string | null>(null);
  comparison = $state.raw<Comparison | null>(null);

  readonly #session: EditorSession;
  readonly #timeline: Pick<TimelineController, 'inTurn'>;
  #asked = 0;

  /** `timeline` is the editor's one controller: a decision takes its turn among the timeline's edits. */
  constructor(session: EditorSession, timeline: Pick<TimelineController, 'inTurn'>) {
    this.#session = session;
    this.#timeline = timeline;
  }

  /** Load the rows and follow the engine; returns the stop function. */
  start(): () => void {
    void this.refresh();
    return engineEvents.on((event) => {
      if (EVENTS.has(event.type) && event.projectId === this.#session.projectId)
        void this.refresh();
    });
  }

  readonly refresh = coalesce(async () => {
    try {
      const state = await engine.workspaceState(this.#session.projectId, {
        include: ['edits'],
        limit: MOST_ROWS,
      });
      this.items = state.edits?.items ?? [];
      this.total = state.edits?.total ?? 0;
      this.error = null;
      this.loaded = true;
    } catch (e) {
      this.error = engineError(e);
    }
  });

  async keep(item: WorkspaceEditItem): Promise<void> {
    const { changeId, spot } = item;
    if (!changeId) return;
    await this.#decide(item, async () => {
      if (item.itemType === 'pending_change') {
        const result = await engine.approveChange(changeId);
        const message = outcomeMessage(result.outcome, result.reason);
        // Neither of these kept the edit as it is: say so as what it is, not as a success.
        if (result.outcome === 'conflict') throw new Error(message);
        if (result.outcome === 'sent_back') return void toast.info(message);
        return message;
      }
      if (spot === undefined) return;
      const target = item.reviewRef ?? { changeId, spot };
      await engine.keepEdits(this.#session.projectId, {
        threadId: item.threadId,
        version: this.#session.timeline?.version,
        edits: [
          {
            ...target,
            label: item.label,
            ...(item.recheck && { recheck: item.recheck }),
            ...(item.check && { check: item.check }),
            ...(item.range && { range: item.range }),
          },
        ],
      });
      return 'Kept.';
    });
  }

  async unkeep(item: WorkspaceEditItem): Promise<void> {
    const { changeId, spot } = item;
    if (!changeId || spot === undefined) return;
    await this.#decide(item, async () => {
      await engine.unkeepEdits(this.#session.projectId, {
        threadId: item.threadId,
        edits: [
          {
            ...(item.reviewRef ?? { changeId, spot }),
            ...(item.recheck && { recheck: item.recheck }),
          },
        ],
      });
      return 'Back in Needs review.';
    });
  }

  async reject(item: WorkspaceEditItem): Promise<void> {
    const { changeId, spot } = item;
    if (!changeId) return;
    await this.#decide(item, async () => {
      if (item.itemType === 'pending_change') {
        await engine.rejectChange(changeId);
        return 'Rejected.';
      }
      if (spot === undefined) return;
      const result = await this.#action({
        action: 'reject_edit',
        branch: item.branch,
        edits: [{ changeId, spot, threadId: item.threadId }],
      });
      // The engine puts an edit back itself only where that is exact.
      if (result.needsManualEdit) throw new Error(result.reason ?? 'Ask the assistant to undo it.');
      return 'Rejected.';
    });
  }

  /** Send the edit back with the editor's words. */
  async revise(item: WorkspaceEditItem, text: string): Promise<boolean> {
    const { changeId, spot, range } = item;
    if (!changeId) return false;
    return this.#decide(item, async () => {
      if (item.itemType === 'pending_change') {
        await engine.reviseChange(changeId, { text });
      } else {
        // The project's model, as the chat would choose it; never the engine's default agent.
        const { hosts } = await engine.hosts();
        const run = requestRun(hosts, this.#session.project?.chatModel);
        await engine.createTask(this.#session.projectId, {
          kind: 'edit',
          ...run,
          instruction: text,
          context: {
            threadId: item.threadId,
            changeId,
            editIndex: spot,
            time: range?.start,
            end: range?.end,
            version: this.#session.timeline?.version,
          },
        });
      }
      return 'Sent to the assistant.';
    });
  }

  async answer(item: WorkspaceEditItem, text: string): Promise<boolean> {
    const { taskId } = item;
    if (!taskId) return false;
    return this.#decide(item, async () => {
      await engine.answerTask(taskId, text);
      return 'Answer sent.';
    });
  }

  /** The editor's call on a cut the assistant wasn't sure about. The pass goes in once every call is made. */
  async choose(item: WorkspaceEditItem, choice: 'cut' | 'keep'): Promise<void> {
    const { changeId, cutIndex } = item;
    if (!changeId || cutIndex === undefined) return;
    await this.#decide(item, async () => {
      const result = await this.#action({
        action: 'decide_calls',
        branch: item.branch,
        changeId,
        choices: [{ index: cutIndex, choice }],
        apply: true,
        applyWhenDone: true,
      });
      return result.applied ? 'The pass is in.' : (result.reason ?? 'Saved.');
    });
  }

  /** Play one side of a row's Before and After. */
  async play(item: WorkspaceEditItem, side: Side): Promise<void> {
    const shown = this.#session.timeline;
    if (!shown) return;
    const asked = ++this.#asked;
    try {
      let change: Change | undefined;
      if (needsChange(item) && item.changeId)
        change = (await engine.changeRecord(item.changeId)).change;
      const versions = compareVersions(item, shown.version, change);
      if (!versions) throw new Error('There is no earlier version to compare.');
      const [before, after] = await Promise.all(
        [versions.before, versions.after].map(async (version) => {
          if (version === shown.version) return shown;
          const read = await engine.timeline(this.#session.projectId, version);
          return read.timeline;
        })
      );
      if (asked !== this.#asked) return;
      const range = compareRange(item, side, before!, after!);
      this.comparison = { item, side, timeline: side === 'before' ? before! : after!, range };
    } catch (e) {
      if (asked === this.#asked) toast.error(engineError(e));
    }
  }

  close(): void {
    this.#asked++;
    this.comparison = null;
  }

  #action(body: EditActionRequest) {
    return engine.editAction(this.#session.projectId, body);
  }

  /**
   * One decision at a time, sent after the timeline edits made before it; its message is shown and the rows are read
   * again.
   */
  async #decide(
    item: WorkspaceEditItem,
    send: () => Promise<string | undefined>
  ): Promise<boolean> {
    if (this.busy) return false;
    this.busy = itemKey(item);
    try {
      let message: string | undefined;
      // The queue says why one failed, and reads the workspace again either way.
      const sent = await this.#timeline.inTurn(async () => void (message = await send()));
      if (!sent) return false;
      if (message) toast.success(message);
      this.close();
      return true;
    } finally {
      this.busy = null;
      await this.refresh();
    }
  }
}

export function provideReview(review: ReviewState): ReviewState {
  return setContext(KEY, review);
}

export function reviewState(): ReviewState {
  return getContext<ReviewState>(KEY);
}
