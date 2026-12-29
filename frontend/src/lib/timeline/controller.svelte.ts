// The timeline's state and commands: view settings, selection, drags and saves. Components only draw it.
import {
  findClipLocation,
  replayOnCopy,
  snapToFrame,
  timelineDuration,
  clipEnd,
  type TimeRange,
  type Timeline,
  type ProposedOp,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import type { ScarletClient } from '@scarlet/shared';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { sourceHasKeys } from '#lib/editor/source.svelte.js';
import { engineError, lockedMessage } from '#lib/engine/errors.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { dragOps, type DragResult, type Gesture, type Tool, type Zone } from './drag';
import { newTrack, removeOps, rippleDeleteOps, splitOps, type TrackTarget } from './edits';
import { finishCaptionImport, importSrt, type CaptionImport } from './captionImport';
import type { Command } from './keyboard';
import type { PlaceMode } from './placement';
import { drop, hoverDrop, placeSource } from './placeSource';
import { beatsOn, type BeatReading } from './beats';
import { compoundAssets, compoundOn, lostApart, makeOps, openedIn } from './compound';
import { apartFrom, detachSoundOps, linkGroup, toggleLinkOps } from './linked';
import { clipsInBox } from './marquee';
import { goTo, goToEdit, goToTimecode, markClip, matchFrame } from './playheadCommands';
import { addMarkerOps, markerAt, markerBeside, type MarkerKind } from './markers';
import { formatDb, formatPan } from './mix';
import { historyStep, type SaveResult, type TimelineEngine } from './save';
import { SaveQueue, type Edit } from './saveQueue.svelte';
export type { Edit };
import { snapPoints, snapToEdge } from './snap';

import { mediaById, toPlayheadOps, type Edge, type EditContext } from './trim';
import { unmoved } from './unmoved';
import { lanes, visibleWindow, zoomAround, type Lane } from './view';

export type ControllerEngine = TimelineEngine & Pick<ScarletClient, 'timeline'>;

/** A press that travels less than this is a click. */
/** Pointer travel under which a press is a click, not a drag. */
export const DRAG_SLOP_PX = 3;
/** A zoom with no other step for this long has stopped: pictures and waveforms are fetched for it then. */
const ZOOM_SETTLE_MS = 150;

const TOOL_KEYS: Partial<Record<Command, Tool>> = {
  toolSelect: 'select',
  toolBlade: 'blade',
  toolRipple: 'ripple',
  toolRoll: 'roll',
  toolSlip: 'slip',
  toolSlide: 'slide',
};

/** The keyboard trims to the playhead: which edge, and whether the rest moves up. */
const PLAYHEAD_TRIMS: Partial<Record<Command, { edge: Edge; ripple: boolean; label: string }>> = {
  trimHead: { edge: 'head', ripple: false, label: 'Trim the start to the playhead' },
  trimTail: { edge: 'tail', ripple: false, label: 'Trim the end to the playhead' },
  rippleTrimHead: { edge: 'head', ripple: true, label: 'Ripple trim the start to the playhead' },
  rippleTrimTail: { edge: 'tail', ripple: true, label: 'Ripple trim the end to the playhead' },
};

type TrackSwitch = 'muted' | 'hidden' | 'locked' | 'solo';
/** What a switch's history entry says, turned off and on. */
const SWITCH_WORDS: Record<TrackSwitch, [string, string]> = {
  muted: ['Unmute', 'Mute'],
  hidden: ['Show', 'Hide'],
  locked: ['Unlock', 'Lock'],
  solo: ['Unsolo', 'Solo'],
};

interface Drag {
  gesture: Gesture;
  /** The timeline time pressed. */
  from: number;
  laneId: string;
  moved: boolean;
  result: DragResult;
  /** The timeline `result` was aimed on. */
  on: Timeline | null;
  /** Tracks made for the empty lanes passed over, so their ids hold still during the drag. */
  made: { laneId: string; track: Track }[];
}

export class TimelineController {
  pps = $state(50);
  /** The zoom held for pictures and waveforms while a zoom gesture runs; null when they follow `pps`. */
  #heldPps = $state<number | null>(null);
  #zoomTimer: ReturnType<typeof setTimeout> | undefined;
  /**
   * The zoom pictures and waveforms are fetched at. During a zoom it stays where the zoom began and they are stretched
   * to fit, so each step does not ask the engine for a new set that the next step throws away.
   */
  picturePps = $derived(this.#heldPps ?? this.pps);
  tool = $state<Tool>('select');
  snapping = $state(true);
  /** The playhead follows the mouse over the timeline. */
  skimming = $state(false);
  /** The timecode display is taking a typed time. */
  timecodeOpen = $state(false);
  linking = $state(true);
  /** Footage with sound is placed as a silent picture and its sound on an audio track, linked. */
  soundApart = $state(false);
  dragging = $state(false);
  snapLine = $state<number | null>(null);
  /** The drag in hand, for what follows it (the two-up trim view). */
  gesture = $state.raw<Gesture | null>(null);
  /** The gap picked, and the timeline it was picked on. */
  selectedGap = $state.raw<(TimeRange & { trackId: string; on: Timeline | null }) | null>(null);
  scrollLeft = $state(0);
  viewWidth = $state(800);
  /** The timeline as it will be once the drag in hand is let go. */
  preview = $state.raw<Timeline | null>(null);
  /** The file being dragged from the media bin, and where it would land. */
  mediaDrag = $state<string | null>(null);
  dropGhost = $state.raw<{ laneId: string; start: number; end: number } | null>(null);
  shortcutsOpen = $state(false);
  markersOpen = $state(false);
  /** Captions read from a file, waiting for the choice to replace the ones there are or add to them. */
  captionImport = $state.raw<CaptionImport | null>(null);
  /** The clip menu open at a point of the page. */
  menu = $state.raw<{ clipId: string; x: number; y: number } | null>(null);
  /** The beats of the music file shown on the timeline. */
  beatReading = $state.raw<BeatReading | null>(null);
  beatsLoading = $state(false);
  #drag: Drag | null = null;
  readonly #saves: SaveQueue;

  readonly session: EditorSession;
  readonly #engine: ControllerEngine;

  constructor(session: EditorSession, engine: ControllerEngine) {
    this.session = session;
    this.#engine = engine;
    this.#saves = new SaveQueue(session, engine);
  }

  /** A save or another queued change is on its way. */
  get busy(): boolean {
    return this.#saves.busy;
  }

  /**
   * The timeline edits are made on: the saved one (or the inside of the compound clip that is open) with every edit
   * still on its way, so an edit made while another saves builds on it. A plain copy: Scarlet's helpers clone timelines, which a state proxy does not survive.
   */
  base = $derived.by(() =>
    openedIn(
      this.#saves.optimistic ??
        (($state.snapshot(this.session.timeline) ?? null) as Timeline | null),
      this.session.opened.at(-1)?.id
    )
  );
  shown = $derived(this.preview ?? this.base);
  fps = $derived.by(() => this.session.project?.settings.fps ?? 30);
  #files = $derived.by(() => mediaById(this.session.project?.media ?? []));
  /** What each media clip plays, by its `mediaId`: the project's files, and the compound clips as `compoundAssets`. */
  media = $derived.by(() => {
    const inside = compoundAssets(this.base, this.#files);
    return inside.length ? mediaById([...this.#files.values(), ...inside]) : this.#files;
  });
  beats = $derived(beatsOn(this.shown, this.beatReading));
  /** Captions belong to the whole video, so a compound clip has no lane for them. */
  lanes: Lane[] = $derived(
    this.shown
      ? lanes(this.shown).filter((l) => !this.session.opened.length || l.kind !== 'caption')
      : []
  );
  duration = $derived(this.shown ? timelineDuration(this.shown) : 0);
  // Two numbers, so a scroll that leaves them as they were wakes nothing that reads `visible`.
  #windowStart = $derived(visibleWindow(this.scrollLeft, this.viewWidth).start);
  #windowEnd = $derived(visibleWindow(this.scrollLeft, this.viewWidth).end);
  /** The timeline times drawn. */
  visible = $derived({ start: this.#windowStart / this.pps, end: this.#windowEnd / this.pps });

  #context(timeline: Timeline): EditContext {
    return { timeline, media: this.media, fps: this.fps };
  }

  /** The clips picked with `clipId`: its linked ones too, unless linked selection is off or one side is asked for. */
  #picked(clipId: string, timeline: Timeline, alone = false): string[] {
    return this.linking && !alone ? linkGroup(clipId, timeline) : [clipId];
  }

  select(clipId: string, how: { additive?: boolean; alone?: boolean } = {}): void {
    if (!this.base) return;
    const group = this.#picked(clipId, this.base, how.alone);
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
    this.selectedGap = { trackId, ...gap, on: this.base };
  }

  /** Drop the selected clips the timeline no longer has: an undo or the assistant's edit took them. */
  pruneSelection(): void {
    const { base, session } = this;
    if (!base) return;
    const left = session.selectedClipIds.filter((id) => findClipLocation(base, id));
    if (left.length < session.selectedClipIds.length) session.selectedClipIds = left;
  }

  clearSelection(): void {
    this.session.selectedClipIds = [];
    this.selectedGap = null;
  }

  /** Select what a box drawn over `laneIds` between two times covers, on top of the `keep` selection. */
  selectBox(
    laneIds: readonly string[],
    from: number,
    to: number,
    keep: readonly string[] = []
  ): void {
    const base = this.base;
    if (!base) return;
    const covered = clipsInBox(base, laneIds, from, to);
    const group = covered
      .flatMap((id) => this.#picked(id, base))
      .filter((id, i, all) => all.indexOf(id) === i);
    this.selectedGap = null;
    this.session.selectedClipIds = keep.concat(group.filter((id) => !keep.includes(id)));
  }

  /**
   * The blade tool: split the clip clicked `x` pixels from the timeline's zero, with its linked sound unless `alone`.
   * A click on its very edge cuts nothing.
   */
  async bladeAt(clipId: string, x: number, alone = false): Promise<void> {
    const base = this.base;
    const at = base && findClipLocation(base, clipId);
    if (!base || !at) return;
    if (at.track.locked) {
      toast.info(lockedMessage(at.track.name));
      return;
    }
    const { playhead } = this.session;
    const points = [playhead, ...base.markers.map((m) => m.time)];
    const clicked = x / this.pps;
    const time = snapToFrame(
      this.snapping ? snapToEdge(clicked, points, this.pps, this.beatTimes(base)).value : clicked,
      this.fps
    );
    const margin = 0.5 / this.fps;
    if (time <= at.clip.timelineIn + margin || time >= clipEnd(at.clip) - margin) return;
    const ids = this.#picked(clipId, base, alone);
    await this.commit(apartFrom(base, ids, splitOps(base, ids, time, this.fps)), 'Split clips');
  }

  /** Move the playhead to a typed timecode, or by a `+` or `-` amount; false for anything else. */
  goToTimecode(text: string): boolean {
    return goToTimecode(this, text);
  }

  /** Move the playhead to the frame `x` pixels from the timeline's zero, as a click on the ruler or a lane does. */
  seekToX(x: number): void {
    const time = Math.min(Math.max(0, x / this.pps), this.duration);
    this.session.seek(snapToFrame(time, this.fps));
  }

  async run(command: Command): Promise<void> {
    const { session, base } = this;
    const tool = TOOL_KEYS[command];
    if (tool) {
      this.tool = tool;
      return;
    }
    const trim = PLAYHEAD_TRIMS[command];
    if (trim) {
      if (!base) return;
      const ops = toPlayheadOps(
        this.#context(base),
        session.selectedClipIds,
        session.playhead,
        trim.edge,
        trim.ripple
      );
      if (!ops.length) toast.info('No clip under the playhead to trim.');
      else await this.commit(ops, trim.label);
      return;
    }
    switch (command) {
      case 'blade':
        if (base) {
          const ops = splitOps(base, session.selectedClipIds, session.playhead, this.fps);
          if (!ops.length) toast.info('No clip under the playhead to split.');
          else await this.commit(ops, 'Split clips');
        }
        return;
      case 'lift':
        return this.#lift();
      case 'rippleDelete':
        if (base) {
          const ops = rippleDeleteOps(base, session.selectedClipIds, session.range);
          const saved = this.edit(ops, 'Ripple delete');
          if (saved) {
            this.clearSelection();
            session.range = null;
            await saved;
          }
        }
        return;
      case 'markIn': {
        if (sourceHasKeys(session)) return session.source.markIn(session.sourceMediaId!);
        const start = session.playhead;
        const end = session.range && session.range.end > start ? session.range.end : this.duration;
        session.range = end > start ? { start, end } : null;
        return;
      }
      case 'markOut': {
        if (sourceHasKeys(session)) return session.source.markOut(session.sourceMediaId!);
        const end = session.playhead;
        const start = session.range && session.range.start < end ? session.range.start : 0;
        session.range = end > start ? { start, end } : null;
        return;
      }
      case 'clearRange':
        if (sourceHasKeys(session)) session.source.clearMarks(session.sourceMediaId!);
        else session.range = null;
        return;
      case 'markClip':
        return markClip(this);
      case 'matchFrame':
        return matchFrame(this);
      case 'previousEdit':
        return goToEdit(this, -1);
      case 'nextEdit':
        return goToEdit(this, 1);
      case 'goToTimecode':
        this.timecodeOpen = true;
        return;
      case 'toggleSkim':
        this.skimming = !this.skimming;
        return;
      case 'fit':
        return this.fit();
      case 'toggleLink':
        return this.toggleLink();
      case 'makeCompound':
        return this.#makeCompound();
      case 'openCompound':
        return this.openCompound(session.selectedClipIds);
      case 'closeCompound':
        return session.closeCompound();
      case 'breakCompound':
        return this.#breakCompound();
      case 'addMarker':
        if (base && markerAt(base.markers, session.playhead, this.fps)) this.markersOpen = true;
        else await this.addMarker('note', '');
        return;
      case 'nextMarker':
        return this.#goToMarker(1);
      case 'previousMarker':
        return this.#goToMarker(-1);
      case 'insert':
      case 'overwrite':
      case 'append':
        await this.place(command);
        return;
      case 'shortcuts':
        this.shortcutsOpen = !this.shortcutsOpen;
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
        // After the edits queued before it, on the head they left.
        await this.#saves.run(command === 'undo' ? 'Undo' : 'Redo', () =>
          historyStep(this.#engine, session.project, command, async () => {
            await session.refresh();
            return session.project;
          })
        );
        return;
    }
  }

  /** A marker on the frame under the playhead. */
  async addMarker(kind: MarkerKind, text: string): Promise<boolean> {
    const at = snapToFrame(this.session.playhead, this.fps);
    if (!this.base && !(await this.ensureTimeline())) return false;
    return this.commit(addMarkerOps(at, kind, text), 'Add a marker');
  }

  /** Move the playhead to the next or previous marker, bringing it into view. */
  #goToMarker(step: 1 | -1): void {
    const at = markerBeside(this.base?.markers ?? [], this.session.playhead, this.fps, step);
    if (at === undefined) {
      toast.info(`No marker ${step > 0 ? 'after' : 'before'} the playhead.`);
      return;
    }
    goTo(this, at);
  }

  /** Delete: close the selected gap, else remove the selected clips and leave their time empty. */
  async #lift(): Promise<void> {
    const { base, selectedGap, session } = this;
    if (!base) return;
    if (selectedGap) {
      const { start, end, trackId, on } = selectedGap;
      const close: TimelineOp = { op: 'rippleDelete', start, end, trackIds: [trackId] };
      // Aimed on the timeline the gap was picked on: an edit refused since may have put its clip back.
      const holds = unmoved(on, [close]);
      const saved = this.edit([close], 'Close a gap', holds);
      if (saved || holds?.(base) === false) this.selectedGap = null;
      await saved;
      return;
    }
    const saved = this.edit(removeOps(base, session.selectedClipIds), 'Delete clips');
    if (saved) this.clearSelection();
    await saved;
  }

  /** Zoom about `x` pixels from the left of the view; the view follows `scrollLeft`. */
  zoom(factor: number, x = this.viewWidth / 2): void {
    const next = zoomAround(this.pps, factor, x, this.scrollLeft);
    this.#heldPps ??= this.pps;
    clearTimeout(this.#zoomTimer);
    this.#zoomTimer = setTimeout(() => (this.#heldPps = null), ZOOM_SETTLE_MS);
    this.pps = next.pps;
    this.scrollLeft = next.scrollLeft;
  }

  fit(): void {
    if (this.duration <= 0) return;
    this.zoom((this.viewWidth - 24) / this.duration / this.pps, 0);
    this.scrollLeft = 0;
  }

  /** Queue an edit and wait for it: false when it was refused (the user is told why). */
  commit(edit: Edit, description: string): Promise<boolean> {
    return this.edit(edit, description) ?? Promise.resolve(false);
  }

  /** `SaveQueue.edit`: the save, or null when there is nothing to make. */
  edit(
    edit: Edit,
    description: string,
    aimed?: (timeline: Timeline) => boolean
  ): Promise<boolean> | null {
    return this.#saves.edit(edit, description, aimed);
  }

  /** `SaveQueue.propose`: steps the engine works out itself. */
  propose(
    steps: ProposedOp[],
    description: string,
    holds?: (timeline: Timeline) => boolean
  ): Promise<SaveResult> {
    return this.#saves.propose(steps, description, holds);
  }

  /** `SaveQueue.inTurn`: a change of the video made elsewhere, in its turn. */
  inTurn(write: () => Promise<void>): Promise<boolean> {
    return this.#saves.inTurn(write);
  }

  /** Press a clip `x` pixels from the timeline's zero, as `moveDrag` counts too: scrolling and zooming move neither. */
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
    if (!this.session.selectedClipIds.includes(clipId)) return;
    const track = this.base && findClipLocation(this.base, clipId)?.track;
    if (track?.locked) {
      toast.info(lockedMessage(track.name));
      return;
    }
    this.#drag = {
      gesture: { tool: this.tool, zone, clipId, ids: [...this.session.selectedClipIds] },
      from: x / this.pps,
      laneId,
      moved: false,
      result: { ops: [], snapLine: null, label: '' },
      on: null,
      made: [],
    };
    this.gesture = this.#drag.gesture;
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
      Math.abs(x - drag.from * this.pps) < DRAG_SLOP_PX &&
      (laneId ?? drag.laneId) === drag.laneId
    ) {
      return;
    }
    drag.moved = true;
    const snapping = this.snapping
      ? {
          pps: this.pps,
          points: snapPoints(base, drag.gesture.ids, this.snapTimes(base)),
          beats: this.beatTimes(base, drag.gesture.ids),
        }
      : null;
    drag.result = dragOps(
      this.#context(base),
      drag.gesture,
      { delta: x / this.pps - drag.from, target: this.#target(drag, laneId) },
      snapping
    );
    drag.on = base;
    this.snapLine = drag.result.snapLine;
    this.preview = this.#previewOf(base, drag.result.ops);
  }

  /** The edit's result to show while dragging; none while the engine would refuse it, which the save then says. */
  #previewOf(base: Timeline, ops: TimelineOp[]): Timeline | null {
    if (!ops.length) return null;
    try {
      return replayOnCopy(base, ops);
    } catch {
      return null;
    }
  }

  async endDrag(): Promise<void> {
    const drag = this.#drag;
    // Every pointer release on the page comes here; with no drag, a save's preview must stay.
    if (!drag) return;
    this.cancelDrag();
    if (!drag.moved) return;
    const { ops, label } = drag.result;
    // A save refused while the pointer rested has changed the video since the drag was aimed.
    await this.edit(ops, label, unmoved(drag.on, ops));
  }

  cancelDrag(): void {
    if (!this.#drag) return;
    this.#drag = null;
    this.dragging = false;
    this.gesture = null;
    this.snapLine = null;
    this.preview = null;
  }

  /** The beats to snap to, without those of the clips left out. */
  beatTimes(base: Timeline, exclude: readonly string[] = []): number[] {
    return beatsOn(base, this.beatReading, exclude).map((b) => b.time);
  }

  /** Times besides clip edges a clip snaps to: the playhead, the markers and the marked range. */
  snapTimes(base: Timeline): number[] {
    const { playhead, range } = this.session;
    return [
      playhead,
      ...base.markers.map((m) => m.time),
      ...(range ? [range.start, range.end] : []),
    ];
  }

  /**
   * The timeline shown, or the project's first one. A project nobody has edited has no saved timeline; reading it
   * from the engine stores Scarlet's empty one (V1 and A1) as the first version, as Scarlet's own editor does, and the
   * workspace is read again. Reads made while one runs share it.
   */
  ensureTimeline(): Promise<Timeline | null> {
    if (this.session.timeline)
      return Promise.resolve(
        openedIn(this.#saves.optimistic ?? this.#saves.current(), this.session.opened.at(-1)?.id)
      );
    this.#starting ??= this.#startTimeline().finally(() => {
      this.#starting = null;
      this.starting = false;
    });
    this.starting = true;
    return this.#starting;
  }

  #starting: Promise<Timeline | null> | null = null;
  /** The engine is asked for the first timeline. */
  starting = $state(false);

  async #startTimeline(): Promise<Timeline | null> {
    try {
      await this.#engine.timeline(this.session.projectId);
    } catch (e) {
      toast.error(
        `This project has no timeline yet, and the engine could not start one: ${engineError(e)}`
      );
      return null;
    }
    await this.session.refresh();
    return this.#saves.current();
  }

  /** Put the source open in the monitor on the timeline. */
  place(mode: PlaceMode | 'append'): Promise<boolean> {
    return placeSource(this, mode);
  }

  beginMediaDrag(mediaId: string): void {
    this.mediaDrag = mediaId;
  }

  endMediaDrag(): void {
    this.mediaDrag = null;
    this.dropGhost = null;
    this.snapLine = null;
  }

  /** Show where the dragged file would land; false where it cannot be dropped. */
  hoverMediaDrop(laneId: string, x: number): boolean {
    return hoverDrop(this, laneId, x);
  }

  /** Drop the dragged file: Overwrite, or Insert with Ctrl or Cmd held. */
  dropMedia(laneId: string, x: number, insert: boolean): Promise<boolean> {
    return drop(this, laneId, x, insert);
  }

  importSrt(file: File): Promise<void> {
    return importSrt(this, file);
  }

  finishCaptionImport(replace: boolean): Promise<void> {
    return finishCaptionImport(this, replace);
  }

  async toggleTrack(track: Track, field: TrackSwitch): Promise<void> {
    const on = !!track[field];
    const op: TimelineOp = { op: 'updateTrack', trackId: track.id, patch: { [field]: !on } };
    await this.commit([op], `${SWITCH_WORDS[field][on ? 0 : 1]} ${track.name}`);
  }

  /** Set a track's level (a linear gain) or pan. The engine allows both on a locked track. */
  async mixTrack(track: Track, patch: { volume: number } | { pan: number }): Promise<void> {
    const said =
      'volume' in patch
        ? `Set the level of ${track.name} to ${formatDb(patch.volume)}`
        : `Pan ${track.name} ${formatPan(patch.pan)}`;
    await this.commit([{ op: 'updateTrack', trackId: track.id, patch }], said);
  }

  /** Ctrl+L: link the selected clips as one shot, or unlink them. */
  async toggleLink(): Promise<void> {
    const base = this.base;
    if (!base) return;
    const ops = toggleLinkOps(base, this.session.selectedClipIds);
    if (!ops.length) {
      toast.info('Select clips on two tracks or more to link them.');
      return;
    }
    const linking = ops[0].op === 'updateClip' && ops[0].patch.link !== null;
    await this.commit(ops, linking ? 'Link clips' : 'Unlink clips');
  }

  async #makeCompound(): Promise<void> {
    const { base, session } = this;
    if (!base) return;
    if (!session.selectedClipIds.length) {
      toast.info('Select the clips to put in a compound clip.');
      return;
    }
    const { ops, clipId } = makeOps(base, session.selectedClipIds);
    const saved = this.edit(ops, 'Make a compound clip');
    if (saved) this.select(clipId);
    await saved;
  }

  /** The compound clip among `clipIds`; null, which is said, when there is none. */
  #compoundAmong(clipIds: readonly string[]) {
    const { base } = this;
    const at = clipIds.map((id) => compoundOn(base, id)).find((c) => c !== null);
    if (!at) toast.info('Select a compound clip.');
    return at ?? null;
  }

  /** Show the inside of the first compound clip among `clipIds`, once it is saved: the engine draws what it has. */
  async openCompound(clipIds: readonly string[]): Promise<void> {
    const at = this.#compoundAmong(clipIds);
    if (!at) return;
    if (this.busy) await this.#saves.inTurn(async () => {});
    this.session.openCompound(at.clip.id);
  }

  async #breakCompound(): Promise<void> {
    const { base } = this;
    const at = this.#compoundAmong(this.session.selectedClipIds);
    if (!base || !at) return;
    const lost = lostApart(base, at.clip.id);
    const saved = this.edit(
      [{ op: 'breakCompound', clipId: at.clip.id }],
      'Take a compound clip apart'
    );
    if (!saved) return;
    const after = this.base?.tracks.flatMap((t) => t.clips.map((c) => c.id)) ?? [];
    this.session.selectedClipIds = after.filter((id) => !findClipLocation(base, id));
    if ((await saved) && lost) toast.info(lost);
  }

  /** Put a picture's sound on an audio track of its own, linked to it. */
  async detachSound(clipId: string): Promise<void> {
    const base = this.base;
    if (!base) return;
    const ops = detachSoundOps(base, clipId, this.media);
    if (!ops.length) {
      toast.info('This clip has no sound of its own to detach.');
      return;
    }
    const saved = this.edit(ops, 'Detach sound');
    if (saved) this.select(clipId);
    await saved;
  }

  /** Open the clip menu at a point; the clip pressed joins the selection unless it is in it already. */
  openMenu(clipId: string, x: number, y: number): void {
    if (!this.session.selectedClipIds.includes(clipId)) this.select(clipId);
    this.menu = { clipId, x, y };
  }
}
