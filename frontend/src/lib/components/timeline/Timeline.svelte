<!--
  The timeline of the open project. It reads the editor session from context, draws Scarlet's timeline, and saves
  every edit to the engine as ops; undo and redo are the engine's version history.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { timelineKeyTarget } from '#lib/keys.js';
  import { onPress } from '#lib/player/focus.js';
  import { spaceIsTaken } from '#lib/player/space.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import { DRAG_SLOP_PX } from '#lib/timeline/controller.svelte.js';
  import { commandFor } from '#lib/timeline/keyboard.js';
  import { engineWaveforms } from '#lib/timeline/waveforms.js';
  import BeatMarks from './BeatMarks.svelte';
  import ClipMenu from './ClipMenu.svelte';
  import CompoundPath from './CompoundPath.svelte';
  import MarkerFlags from './MarkerFlags.svelte';
  import CueMarkers from '#lib/components/cues/CueMarkers.svelte';
  import Ruler from './Ruler.svelte';
  import ShortcutsSheet from './ShortcutsSheet.svelte';
  import { showTime } from '#lib/timeline/playheadCommands.js';
  import Toolbar from './Toolbar.svelte';
  import TrackHeader from './TrackHeader.svelte';
  import TrackLane from './TrackLane.svelte';

  const session = editorSession();
  const review = reviewState();
  const controller = timelineController();
  const waveforms = engineWaveforms(engine);
  const frameUrl = (mediaId: string, time: number, width: number) =>
    engine.frameUrl(mediaId, time, width);

  let scroller = $state<HTMLElement | null>(null);

  const srtUrl = $derived(
    session.project?.head && controller.lanes.some((l) => l.kind === 'caption' && l.track)
      ? engine.srtUrl(session.projectId, session.project.head)
      : null
  );
  // Room to drop a clip past the end.
  const width = $derived(
    Math.max(controller.viewWidth, controller.duration * controller.pps + controller.viewWidth / 2)
  );

  // The view follows a zoom, after the content has its new width.
  $effect(() => {
    const left = controller.scrollLeft;
    void width;
    if (scroller && Math.abs(scroller.scrollLeft - left) > 1) scroller.scrollLeft = left;
  });

  // A compound clip opened or closed shows another timeline, at another time.
  $effect(() => {
    void session.opened;
    untrack(() => {
      controller.selectedGap = null;
      showTime(controller, session.playhead);
    });
  });

  // The view follows a playhead that leaves it: playing turns the page, a jump (the transport, a timecode) centres it.
  // Only the playhead's own moves count, so zooming or scrolling away from it stays put.
  $effect(() => {
    const time = session.playhead;
    untrack(() => {
      if (!session.playing) return showTime(controller, time);
      const x = time * controller.pps;
      if (x < controller.scrollLeft || x > controller.scrollLeft + controller.viewWidth) {
        controller.scrollLeft = x;
      }
    });
  });

  /** Ctrl or Cmd with the wheel zooms about the pointer. The listener must be able to stop the page zoom. */
  function zoomWheel(node: HTMLElement) {
    const onwheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      controller.zoom(Math.exp(-e.deltaY / 300), e.clientX - node.getBoundingClientRect().left);
    };
    node.addEventListener('wheel', onwheel, { passive: false });
    return () => node.removeEventListener('wheel', onwheel);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || !timelineKeyTarget(e.target, e.key)) return;
    // Before/After covers the player: an edit now would land on a cut the editor cannot see.
    if (review?.comparison) return;
    const command = commandFor(e);
    if (!command || (e.key === ' ' && spaceIsTaken(e.target))) return;
    e.preventDefault();
    void controller.run(command);
  }

  /** The timeline's zero on screen: the content box scrolls with the clips. */
  let content = $state<HTMLElement>();
  const timelineX = (e: MouseEvent) => e.clientX - (content?.getBoundingClientRect().left ?? 0);
  const timelineY = (e: MouseEvent) => e.clientY - (content?.getBoundingClientRect().top ?? 0);

  /** A press on empty space, until it is let go: a click, or a box being drawn. */
  let press: {
    clientX: number;
    clientY: number;
    x: number;
    y: number;
    gap: boolean;
    touch: boolean;
    /** The selection the box adds to, with Shift, Ctrl or Cmd held. */
    keep: string[];
    additive: boolean;
    moved: boolean;
  } | null = null;
  /** The box drawn, in the content's own pixels. */
  let box = $state.raw<{ left: number; top: number; width: number; height: number } | null>(null);
  /** The click that follows a box drawn from a gap back onto it must not select the gap. */
  let drewBox = false;

  /**
   * A press on empty space (a lane, a gap, below the tracks), as in Final Cut: a click moves the playhead there and
   * clears the selection, a drag draws a box that selects the clips it covers. The ruler is what scrubs.
   */
  function onEmptyDown(e: PointerEvent & { currentTarget: HTMLElement }) {
    drewBox = false;
    if (e.button !== 0 || !(e.target instanceof HTMLElement)) return;
    const gap = e.target.closest('[data-gap]');
    if (e.target !== e.currentTarget && !e.target.matches('[data-lane]') && !gap) return;
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    press = {
      clientX: e.clientX,
      clientY: e.clientY,
      x: timelineX(e),
      y: timelineY(e),
      gap: !!gap,
      touch: e.pointerType === 'touch',
      keep: additive ? [...session.selectedClipIds] : [],
      additive,
      moved: false,
    };
  }

  /** The lanes the box between two screen heights crosses. */
  function lanesBetween(a: number, b: number): string[] {
    const [top, bottom] = a < b ? [a, b] : [b, a];
    return [...(content?.querySelectorAll<HTMLElement>('[data-lane]') ?? [])]
      .filter((node) => {
        const lane = node.getBoundingClientRect();
        return lane.top < bottom && lane.bottom > top;
      })
      .map((node) => node.dataset.lane!);
  }

  /** A touch drag scrolls the timeline, so only a mouse or pen draws a box. */
  function drawBox(e: PointerEvent) {
    if (!press || press.touch) return;
    const travelled = Math.hypot(e.clientX - press.clientX, e.clientY - press.clientY);
    if (!press.moved && travelled < DRAG_SLOP_PX) return;
    press.moved = drewBox = true;
    const x = Math.max(0, timelineX(e));
    const y = Math.max(0, timelineY(e));
    box = {
      left: Math.min(press.x, x),
      top: Math.min(press.y, y),
      width: Math.abs(x - press.x),
      height: Math.abs(y - press.y),
    };
    controller.selectBox(
      lanesBetween(press.clientY, e.clientY),
      box.left / controller.pps,
      (box.left + box.width) / controller.pps,
      press.keep
    );
  }

  function release() {
    if (press && !press.moved) {
      controller.seekToX(press.x);
      if (!press.gap && !press.additive) controller.clearSelection();
    }
    press = null;
    box = null;
  }

  /** Skimming: with no button held, the playhead follows the mouse. */
  function skim(e: PointerEvent) {
    if (!controller.skimming || e.buttons || e.pointerType === 'touch') return;
    if (session.playing || controller.dragging || controller.menu) return;
    controller.seekToX(timelineX(e));
  }

  /** Pointer only: the ruler, a slider, is the keyboard's way to move the playhead. */
  function emptyPresses(node: HTMLElement) {
    const down = (e: PointerEvent) =>
      onEmptyDown(e as PointerEvent & { currentTarget: HTMLElement });
    const click = (e: MouseEvent) => {
      if (drewBox) e.stopPropagation();
      drewBox = false;
    };
    node.addEventListener('pointerdown', down);
    node.addEventListener('pointermove', skim);
    node.addEventListener('click', click, true);
    return () => {
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', skim);
      node.removeEventListener('click', click, true);
    };
  }

  /** Where the pointer last was during a clip's drag: a scroll moves the timeline under it. */
  let dragAt: PointerEvent | null = null;

  function dragTo(e: PointerEvent) {
    dragAt = e;
    const over = document.elementFromPoint?.(e.clientX, e.clientY);
    const lane = over?.closest<HTMLElement>('[data-lane]')?.dataset.lane;
    controller.moveDrag(timelineX(e), lane ?? null);
  }

  function onpointermove(e: PointerEvent) {
    if (e.buttons & 1) drawBox(e);
    if (controller.dragging) dragTo(e);
  }

  /** The headers and the lanes are two scrollers, so headers stay put sideways. Up and down they move as one. */
  let headers = $state<HTMLElement>();
  /** Where the headers were last put, to tell their own scroll from the echo of the lanes'. */
  let followed = 0;

  function onheaderscroll() {
    if (!headers || !scroller || headers.scrollTop === followed) return;
    scroller.scrollTop = headers.scrollTop;
    headers.scrollTop = followed = scroller.scrollTop;
  }

  function onscroll(e: UIEvent & { currentTarget: HTMLElement }) {
    controller.scrollLeft = e.currentTarget.scrollLeft;
    if (headers) {
      headers.scrollTop = e.currentTarget.scrollTop;
      followed = headers.scrollTop;
    }
    if (controller.dragging && dragAt) dragTo(dragAt);
  }
</script>

<svelte:window
  {onkeydown}
  {onpointermove}
  onpointerup={() => {
    release();
    dragAt = null;
    void controller.endDrag();
  }}
  onpointercancel={() => {
    press = null;
    box = null;
    dragAt = null;
    controller.cancelDrag();
  }}
/>

{#snippet retry()}
  <button
    type="button"
    class="btn-sm"
    disabled={controller.starting}
    onclick={() => void (session.error ? session.refresh() : controller.ensureTimeline())}
  >
    Try again
  </button>
{/snippet}

<section
  aria-label="Timeline"
  aria-busy={controller.busy}
  data-timeline-keys
  class="flex h-full min-h-0 flex-col"
  {@attach onPress(() => (session.sourceFocused = false))}
>
  <Toolbar {controller} {srtUrl} />
  <CompoundPath {controller} />
  {#if !controller.shown}
    <EmptyState
      title={session.error ? 'The timeline could not be loaded' : 'No timeline yet'}
      description={session.error ??
        (controller.starting ? 'Starting one.' : 'The engine starts one when the project opens.')}
      action={retry}
    />
  {:else}
    <div class="flex min-h-0 flex-1">
      <div
        class="w-60 shrink-0 overflow-y-auto border-r [scrollbar-width:none] max-md:w-32 md:pointer-coarse:w-72"
        bind:this={headers}
        onscroll={onheaderscroll}
      >
        <div class="h-6 border-b bg-surface-2"></div>
        {#each controller.lanes as lane (lane.id)}
          <TrackHeader {lane} {controller} />
        {/each}
        <!-- Room to follow the lanes past their sideways scrollbar. -->
        <div class="h-4"></div>
      </div>
      <div
        class="min-w-0 flex-1 overflow-x-auto"
        bind:this={scroller}
        bind:clientWidth={controller.viewWidth}
        {onscroll}
        {@attach zoomWheel}
      >
        <div
          class="relative min-h-full select-none"
          style:width="{width}px"
          bind:this={content}
          {@attach emptyPresses}
        >
          <Ruler {controller} />
          <MarkerFlags {controller} />
          <CueMarkers {controller} />
          <BeatMarks {controller} />
          {#each controller.lanes as lane (lane.id)}
            <TrackLane {lane} {controller} {waveforms} {frameUrl} />
          {/each}
          {#if session.range}
            <div
              class="pointer-events-none absolute inset-y-0 border-x border-accent bg-accent-soft"
              style:left="{session.range.start * controller.pps}px"
              style:width="{(session.range.end - session.range.start) * controller.pps}px"
            ></div>
          {/if}
          {#if box}
            <div
              data-testid="marquee"
              class="pointer-events-none absolute border border-accent bg-accent-soft"
              style:left="{box.left}px"
              style:top="{box.top}px"
              style:width="{box.width}px"
              style:height="{box.height}px"
            ></div>
          {/if}
          {#if controller.snapLine !== null}
            <div
              class="pointer-events-none absolute inset-y-0 w-px bg-warn"
              style:left="{controller.snapLine * controller.pps}px"
            ></div>
          {/if}
          <div
            data-testid="playhead"
            class="pointer-events-none absolute inset-y-0 w-px bg-danger"
            style:left="{session.playhead * controller.pps}px"
          ></div>
        </div>
      </div>
    </div>
  {/if}
</section>

<ClipMenu {controller} />

{#if controller.shortcutsOpen}
  <ShortcutsSheet onclose={() => (controller.shortcutsOpen = false)} />
{/if}
