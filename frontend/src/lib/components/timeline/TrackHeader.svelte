<!-- A lane's name with its mute and hide switches. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import type { Lane } from '#lib/timeline/view.js';
  import { LANE_HEIGHT } from './laneHeight';

  let { lane, controller }: { lane: Lane; controller: TimelineController } = $props();
  const track = $derived(lane.track);
</script>

<div class="flex items-center gap-1 border-b px-2 {LANE_HEIGHT[lane.kind]}">
  <span class="min-w-0 flex-1 truncate text-meta text-fg-2" title={lane.name}>{lane.name}</span>
  {#if track && lane.kind !== 'caption'}
    <button
      type="button"
      class="btn-sm btn-icon btn-ghost"
      aria-pressed={track.muted}
      aria-label="Mute {lane.name}"
      disabled={controller.busy}
      onclick={() => controller.toggleTrack(track, 'muted')}
    >
      <Icon name={track.muted ? 'volume-x' : 'volume-2'} />
    </button>
  {/if}
  {#if track && lane.kind !== 'audio'}
    <button
      type="button"
      class="btn-sm btn-ghost"
      aria-pressed={track.hidden}
      aria-label="Hide {lane.name}"
      disabled={controller.busy}
      onclick={() => controller.toggleTrack(track, 'hidden')}
    >
      {track.hidden ? 'Off' : 'On'}
    </button>
  {/if}
</div>
