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
  import { reviewState } from '#lib/review/review.svelte.js';
  import { commandFor } from '#lib/timeline/keyboard.js';
  import { engineWaveforms } from '#lib/timeline/waveforms.js';
  import ClipMenu from './ClipMenu.svelte';
  import MarkerFlags from './MarkerFlags.svelte';
  import CueMarkers from '#lib/components/cues/CueMarkers.svelte';
  import Ruler from './Ruler.svelte';
  import ShortcutsSheet from './ShortcutsSheet.svelte';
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

  // While playing, turn the page when the playhead leaves the view.
  $effect(() => {
    if (!session.playing) return;
    const x = session.playhead * controller.pps;
    untrack(() => {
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
    if (!command) return;
    e.preventDefault();
    void controller.run(command);
  }

  /** The timeline's zero on screen: the content box scrolls with the clips. */
  let content = $state<HTMLElement>();
  const timelineX = (e: PointerEvent) => e.clientX - (content?.getBoundingClientRect().left ?? 0);
  let scrubbing = false;

  /**
   * A press on empty space (a lane, a gap, below the tracks) moves the playhead there and clears the selection, and a
   * drag scrubs, as in Final Cut and Resolve. A gap keeps its click, which selects it.
   */
  function onEmptyDown(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (e.button !== 0 || !(e.target instanceof HTMLElement)) return;
    const gap = e.target.closest('[data-gap]');
    if (e.target !== e.currentTarget && !e.target.matches('[data-lane]') && !gap) return;
    controller.seekToX(timelineX(e));
    if (gap) return;
    controller.clearSelection();
    scrubbing = true;
  }

  /** Pointer only: the ruler, a slider, is the keyboard's way to move the playhead. */
  function emptyPresses(node: HTMLElement) {
    const down = (e: PointerEvent) =>
      onEmptyDown(e as PointerEvent & { currentTarget: HTMLElement });
    node.addEventListener('pointerdown', down);
    return () => node.removeEventListener('pointerdown', down);
  }

  function onpointermove(e: PointerEvent) {
    if (scrubbing && e.buttons & 1) controller.seekToX(timelineX(e));
    if (!controller.dragging) return;
    const over = document.elementFromPoint?.(e.clientX, e.clientY);
    const lane = over?.closest<HTMLElement>('[data-lane]')?.dataset.lane;
    controller.moveDrag(e.clientX, lane ?? null);
  }
</script>

<svelte:window
  {onkeydown}
  {onpointermove}
  onpointerup={() => {
    scrubbing = false;
    void controller.endDrag();
  }}
  onpointercancel={() => {
    scrubbing = false;
    controller.cancelDrag();
  }}
/>

<section
  aria-label="Timeline"
  aria-busy={controller.busy}
  data-timeline-keys
  class="flex h-full min-h-0 flex-col"
>
  <Toolbar {controller} {srtUrl} />
  {#if !controller.shown}
    <EmptyState
      title={session.error ? 'The timeline could not be loaded' : 'No timeline yet'}
      description={session.error ?? 'It appears once the project has one.'}
    />
  {:else}
    <div class="flex min-h-0 flex-1 overflow-y-auto">
      <div class="w-60 shrink-0 border-r max-md:w-32 md:pointer-coarse:w-72">
        <div class="h-6 border-b bg-surface-2"></div>
        {#each controller.lanes as lane (lane.id)}
          <TrackHeader {lane} {controller} />
        {/each}
      </div>
      <div
        class="min-w-0 flex-1 overflow-x-auto"
        bind:this={scroller}
        bind:clientWidth={controller.viewWidth}
        onscroll={(e) => (controller.scrollLeft = e.currentTarget.scrollLeft)}
        {@attach zoomWheel}
      >
        <div
          class="relative min-h-full"
          style:width="{width}px"
          bind:this={content}
          {@attach emptyPresses}
        >
          <Ruler {controller} />
          <MarkerFlags {controller} />
          <CueMarkers {controller} />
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
