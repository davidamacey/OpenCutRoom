<!--
  A lane's name with its switches (lock, solo, mute, hide) and its level and pan. On a phone the switches are in the
  popover, so that the name keeps its room.
-->
<script lang="ts">
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import type { Lane } from '#lib/timeline/view.js';
  import { LANE_HEIGHT } from './laneHeight';
  import TrackMix from './TrackMix.svelte';
  import TrackSwitches from './TrackSwitches.svelte';

  let { lane, controller }: { lane: Lane; controller: TimelineController } = $props();
  const track = $derived(lane.track);
</script>

<div class="flex items-center gap-1 border-b px-2 {LANE_HEIGHT[lane.kind]}">
  <span class="min-w-0 flex-1 truncate text-meta text-fg-2" title={lane.name}>{lane.name}</span>
  {#if track}
    <div class="contents max-md:hidden">
      <TrackSwitches {track} {controller} />
    </div>
    <TrackMix {track} {controller} />
  {/if}
</div>
