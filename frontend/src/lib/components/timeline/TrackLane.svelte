<!-- One lane: the clips in view and, on picture and sound tracks, the gaps that can be closed. -->
<script lang="ts">
  import { clipEnd, formatTimecode } from '@scarlet/timeline';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { findGaps } from '#lib/timeline/overlap.js';
  import type { Lane } from '#lib/timeline/view.js';
  import type { WaveformLoader } from '#lib/timeline/waveforms.js';
  import ClipBlock from './ClipBlock.svelte';
  import { LANE_HEIGHT } from './laneHeight';

  let {
    lane,
    controller,
    waveforms,
    frameUrl,
  }: {
    lane: Lane;
    controller: TimelineController;
    waveforms: WaveformLoader;
    frameUrl: (mediaId: string, time: number, width: number) => string;
  } = $props();

  const inView = (start: number, end: number) =>
    end >= controller.visible.start && start <= controller.visible.end;
  const clips = $derived((lane.track?.clips ?? []).filter((c) => inView(c.timelineIn, clipEnd(c))));
  const gaps = $derived(
    lane.track && lane.kind !== 'caption'
      ? findGaps(lane.track).filter((g) => inView(g.start, g.end))
      : []
  );
  const ghost = $derived(controller.dropGhost?.laneId === lane.id ? controller.dropGhost : null);

  /** Pixels from the lane's left edge, which is the timeline's zero. */
  const laneX = (e: DragEvent) =>
    e.clientX - (e.currentTarget as HTMLElement).getBoundingClientRect().left;
</script>

<div
  data-lane={lane.id}
  role="group"
  aria-label={lane.name}
  class={['relative border-b', LANE_HEIGHT[lane.kind], lane.track?.hidden && 'opacity-50']}
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) controller.clearSelection();
  }}
  ondragover={(e) => {
    // Only a file dragged from the media bin; the browser's own drops are left alone.
    if (!controller.mediaDrag || !controller.hoverMediaDrop(lane.id, laneX(e))) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  }}
  ondragleave={(e) => {
    if (ghost && !e.currentTarget.contains(e.relatedTarget as Node | null)) {
      controller.dropGhost = null;
      controller.snapLine = null;
    }
  }}
  ondrop={(e) => {
    if (!controller.mediaDrag) return;
    e.preventDefault();
    void controller.dropMedia(lane.id, laneX(e), e.ctrlKey || e.metaKey);
  }}
>
  {#if ghost}
    <div
      class="pointer-events-none absolute inset-y-0.5 rounded-chip border-2 border-dashed border-accent bg-accent-soft"
      style:left="{ghost.start * controller.pps}px"
      style:width="{(ghost.end - ghost.start) * controller.pps}px"
    ></div>
  {/if}
  {#each gaps as gap (gap.start)}
    {let selected = $derived(
      controller.selectedGap?.trackId === lane.id && controller.selectedGap.start === gap.start
    )}
    <button
      type="button"
      aria-pressed={selected}
      aria-label="Gap from {formatTimecode(gap.start, controller.fps)} to {formatTimecode(
        gap.end,
        controller.fps
      )}"
      class={[
        'absolute inset-y-0.5 rounded-chip border border-dashed',
        selected ? 'border-warn bg-warn-soft' : 'border-transparent',
      ]}
      style:left="{gap.start * controller.pps}px"
      style:width="{(gap.end - gap.start) * controller.pps}px"
      onclick={() => controller.selectGap(lane.id, gap)}
    ></button>
  {/each}
  {#each clips as clip (clip.id)}
    <ClipBlock
      {clip}
      kind={lane.kind}
      laneId={lane.id}
      locked={!!lane.track?.locked}
      {controller}
      {waveforms}
      {frameUrl}
    />
  {/each}
</div>
