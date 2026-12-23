<!-- A lane's name with its switches (lock, solo, mute, hide) and its level and pan. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import type { Lane } from '#lib/timeline/view.js';
  import { LANE_HEIGHT } from './laneHeight';
  import TrackMix from './TrackMix.svelte';
  import { Headphones, Lock, LockOpen } from './trackIcons';

  let { lane, controller }: { lane: Lane; controller: TimelineController } = $props();
  const track = $derived(lane.track);
  const sound = $derived(lane.kind !== 'caption');
</script>

<div class="flex items-center gap-1 border-b px-2 {LANE_HEIGHT[lane.kind]}">
  <span class="min-w-0 flex-1 truncate text-meta text-fg-2" title={lane.name}>{lane.name}</span>
  {#if track}
    <button
      type="button"
      class="btn-sm btn-icon btn-ghost"
      aria-pressed={!!track.locked}
      aria-label="Lock {lane.name}"
      title={track.locked ? 'Locked: no edit changes its clips' : 'Lock the track'}
      disabled={controller.busy}
      onclick={() => controller.toggleTrack(track, 'locked')}
    >
      {#if track.locked}<Lock size={16} class="shrink-0" />{:else}<LockOpen
          size={16}
          class="shrink-0"
        />{/if}
    </button>
    {#if sound}
      <button
        type="button"
        class="btn-sm btn-icon btn-ghost"
        aria-pressed={!!track.solo}
        aria-label="Solo {lane.name}"
        title="Solo: hear only the soloed tracks"
        disabled={controller.busy}
        onclick={() => controller.toggleTrack(track, 'solo')}
      >
        <Headphones size={16} class="shrink-0" />
      </button>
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
    {#if lane.kind !== 'audio'}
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
    {#if sound}
      <TrackMix {track} {controller} />
    {/if}
  {/if}
</div>
