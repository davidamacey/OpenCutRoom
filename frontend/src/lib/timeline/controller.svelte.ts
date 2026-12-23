// The timeline's state and commands: view settings, selection, drags and saves. Components only draw it.
import {
  applyOps,
  replayOnCopy,
  timelineDuration,
  type TimeRange,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { dragOps, type DragResult, type Gesture, type Tool, type Zone } from './drag';
import {
  captionImportOps,
  newTrack,
  removeOps,
  rippleDeleteOps,
  splitOps,
  type TrackTarget,
} from './edits';
import type { Command } from './keyboard';
import { expandWithLinkedClips } from './linked';
import { historyStep, saveOps, type SaveResult, type TimelineEngine } from './save';
import { snapPoints } from './snap';
import { MAX_SRT_BYTES, parseSrt } from './srt';
import { mediaById, type EditContext } from './trim';
import { lanes, zoomAround, type Lane } from './view';

export type ControllerEngine = TimelineEngine;

/** A press that travels less than this is a click. */
const DRAG_SLOP_PX = 3;
/** Drawn past both sides of the view, so a short scroll shows no blank clips. */
const OVERSCAN_PX = 300;

interface Drag {
  gesture: Gesture;
  x: number;
  laneId: string;
  moved: boolean;
  result: DragResult;
  /** Tracks made for the empty lanes passed over, so their ids hold still during the drag. */
  made: { laneId: string; track: Track }[];
}

export class TimelineController {
  pps = $state(50);
  tool = $state<Tool>('select');
  snapping = $state(true);
  linking = $state(true);
  busy = $state(false);
  dragging = $state(false);
  snapLine = $state<number | null>(null);
  selectedGap = $state.raw<(TimeRange & { trackId: string }) | null>(null);
  scrollLeft = $state(0);
  viewWidth = $state(800);
  /** The timeline as it will be once the drag or save in hand is done. */
  preview = $state.raw<Timeline | null>(null);
  #drag: Drag | null = null;

  readonly session: EditorSession;
  readonly #engine: ControllerEngine;

  constructor(session: EditorSession, engine: ControllerEngine) {
    this.session = session;
    this.#engine = engine;
  }

  /** A plain copy: Scarlet's helpers clone timelines, which a state proxy does not survive. */
  base = $derived.by(() => ($state.snapshot(this.session.timeline) ?? null) as Timeline | null);
  shown = $derived(this.preview ?? this.base);
  fps = $derived.by(() => this.session.project?.settings.fps ?? 30);
  media = $derived.by(() => mediaById(this.session.project?.media ?? []));
  lanes: Lane[] = $derived(this.shown ? lanes(this.shown) : []);
  duration = $derived(this.shown ? timelineDuration(this.shown) : 0);
  /** The timeline times drawn. */
  visible = $derived({
    start: Math.max(0, (this.scrollLeft - OVERSCAN_PX) / this.pps),
    end: (this.scrollLeft + this.viewWidth + OVERSCAN_PX) / this.pps,
  });

  #context(timeline: Timeline): EditContext {
    return { timeline, media: this.media, fps: this.fps };
  }

  select(clipId: string, how: { additive?: boolean; alone?: boolean } = {}): void {
    if (!this.base) return;
    const group =
      this.linking && !how.alone
        ? [...expandWithLinkedClips([clipId], this.base, this.fps)]
        : [clipId];
    const current = this.session.selectedClipIds;
    this.selectedGap = null;
    if (!how.additive) this.session.selectedClipIds = group;
    else if (current.includes(clipId)) {
      this.session.selectedClipIds = current.filter((id) => !group.includes(id));
    } else {
      this.session.selectedClipIds = current.concat(group.filter((id) => !current.includes(id)));
    }
  }

  selectGap(trackId: string, gap: TimeRange): void {
    this.session.selectedClipIds = [];
    this.selectedGap = { trackId, ...gap };
  }

  clearSelection(): void {
    this.session.selectedClipIds = [];
    this.selectedGap = null;
  }

  async run(command: Command): Promise<void> {
    const { session, base } = this;
    switch (command) {
      case 'blade':
        if (base) {
          const ops = splitOps(base, session.selectedClipIds, session.playhead, this.fps);
          await this.commit(ops, 'Split clips');
        }
        return;
      case 'lift':
        return this.#lift();
      case 'rippleDelete':
        if (base) {
          const ops = rippleDeleteOps(base, session.selectedClipIds, session.range);
          if (await this.commit(ops, 'Ripple delete')) {
            this.clearSelection();
            session.range = null;
          }
        }
        return;
      case 'markIn': {
        const start = session.playhead;
        const end = session.range && session.range.end > start ? session.range.end : this.duration;
        session.range = end > start ? { start, end } : null;
        return;
      }
      case 'markOut': {
        const end = session.playhead;
        const start = session.range && session.range.start < end ? session.range.start : 0;
        session.range = end > start ? { start, end } : null;
        return;
      }
      case 'clearRange':
        session.range = null;
        return;
      case 'toggleSnap':
        this.snapping = !this.snapping;
        return;
      case 'zoomIn':
        return this.zoom(1.5);
      case 'zoomOut':
        return this.zoom(1 / 1.5);
      case 'cancel':
        if (this.#drag) this.cancelDrag();
        else this.clearSelection();
        return;
      case 'undo':
      case 'redo':
        await this.#saving(() => historyStep(this.#engine, session.project!, command));
        return;
    }
  }

  /** Delete: close the selected gap, else remove the selected clips and leave their time empty. */
  async #lift(): Promise<void> {
    const { base, selectedGap, session } = this;
    if (!base) return;
    if (selectedGap) {
      const { start, end, trackId } = selectedGap;
      const close: TimelineOp = { op: 'rippleDelete', start, end, trackIds: [trackId] };
      if (await this.commit([close], 'Close a gap')) this.selectedGap = null;
      return;
    }
    const ops = removeOps(base, session.selectedClipIds);
    if (await this.commit(ops, 'Delete clips')) this.clearSelection();
  }

  /** Zoom about `x` pixels from the left of the view; the view follows `scrollLeft`. */
  zoom(factor: number, x = this.viewWidth / 2): void {
    const next = zoomAround(this.pps, factor, x, this.scrollLeft);
    this.pps = next.pps;
    this.scrollLeft = next.scrollLeft;
  }

  fit(): void {
    if (this.duration <= 0) return;
    this.zoom((this.viewWidth - 24) / this.duration / this.pps, 0);
    this.scrollLeft = 0;
  }

  /** Check the ops here, show their result, and have the engine save them. One save runs at a time. */
  async commit(ops: TimelineOp[], description: string): Promise<boolean> {
    const base = this.base;
    if (this.busy || !base || !ops.length) return false;
    let result: Timeline;
    try {
      result = applyOps(base, ops);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
      return false;
    }
    this.preview = result;
    return this.#saving(() =>
      saveOps(this.#engine, this.session.projectId, base.version, ops, description)
    );
  }

  async #saving(write: () => Promise<SaveResult>): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    try {
      const result = await write();
      if (!result.ok) toast.error(result.message);
      await this.session.refresh();
      return result.ok;
    } finally {
      this.preview = null;
      this.busy = false;
    }
  }

  startDrag(
    clipId: string,
    zone: Zone,
    x: number,
    laneId: string,
    how: { additive?: boolean; alone?: boolean } = {}
  ): void {
    // Pressing a selected clip keeps the selection, so several can be dragged together.
    if (how.additive || how.alone || !this.session.selectedClipIds.includes(clipId)) {
      this.select(clipId, how);
    }
    if (this.busy || !this.session.selectedClipIds.includes(clipId)) return;
    this.#drag = {
      gesture: { tool: this.tool, zone, clipId, ids: [...this.session.selectedClipIds] },
      x,
      laneId,
      moved: false,
      result: { ops: [], snapLine: null, label: '' },
      made: [],
    };
    this.dragging = true;
  }

  /** The track a dragged clip would move to when the pointer is over another lane. */
  #target(drag: Drag, laneId: string | null): TrackTarget | null {
    if (!laneId || laneId === drag.laneId) return null;
    // In the preview an empty lane that was dropped on is the new track, under the track's id.
    const made = drag.made.find((m) => m.laneId === laneId || m.track.id === laneId);
    if (made) return { create: made.track };
    const lane = this.lanes.find((l) => l.id === laneId);
    // Over a lane of another kind the clip stays on its track and only moves in time.
    if (!lane || lane.kind !== this.lanes.find((l) => l.id === drag.laneId)?.kind) return null;
    if (lane.track) return { trackId: lane.track.id };
    const track = newTrack(lane.kind, lane.name);
    drag.made.push({ laneId: lane.id, track });
    return { create: track };
  }

  moveDrag(x: number, laneId: string | null): void {
    const drag = this.#drag;
    const base = this.base;
    if (!drag || !base) return;
    if (
      !drag.moved &&
      Math.abs(x - drag.x) < DRAG_SLOP_PX &&
      (laneId ?? drag.laneId) === drag.laneId
    ) {
      return;
    }
    drag.moved = true;
    const snapping = this.snapping
      ? {
          pps: this.pps,
          points: snapPoints(base, drag.gesture.ids, [
            this.session.playhead,
            ...base.markers.map((m) => m.time),
            ...(this.session.range ? [this.session.range.start, this.session.range.end] : []),
          ]),
        }
      : null;
    drag.result = dragOps(
      this.#context(base),
      drag.gesture,
      { delta: (x - drag.x) / this.pps, target: this.#target(drag, laneId) },
      snapping
    );
    this.snapLine = drag.result.snapLine;
    this.preview = drag.result.ops.length ? replayOnCopy(base, drag.result.ops) : null;
  }

  async endDrag(): Promise<void> {
    const drag = this.#drag;
    this.cancelDrag();
    if (drag?.moved) await this.commit(drag.result.ops, drag.result.label);
  }

  cancelDrag(): void {
    this.#drag = null;
    this.dragging = false;
    this.snapLine = null;
    this.preview = null;
  }

  async importSrt(file: File): Promise<void> {
    if (file.size > MAX_SRT_BYTES) {
      toast.error('This subtitle file is too large to import.');
      return;
    }
    const cues = parseSrt(await file.text());
    if (!cues.length) {
      toast.error('No captions found in this file.');
      return;
    }
    if (this.base) await this.commit(captionImportOps(this.base, cues), 'Import captions');
  }

  async toggleTrack(track: Track, field: 'muted' | 'hidden'): Promise<void> {
    const op: TimelineOp = {
      op: 'updateTrack',
      trackId: track.id,
      patch: { [field]: !track[field] },
    };
    const change = field === 'muted' ? ['Unmute', 'Mute'] : ['Show', 'Hide'];
    await this.commit([op], `${change[track[field] ? 0 : 1]} ${track.name}`);
  }
}
