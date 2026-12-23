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
</script>

<div
  data-lane={lane.id}
  role="group"
  aria-label={lane.name}
  class={['relative border-b', LANE_HEIGHT[lane.kind], lane.track?.hidden && 'opacity-50']}
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) controller.clearSelection();
  }}
>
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
    <ClipBlock {clip} kind={lane.kind} laneId={lane.id} {controller} {waveforms} {frameUrl} />
  {/each}
</div>
