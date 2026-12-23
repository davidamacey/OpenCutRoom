<!--
  A track's switches: lock, and solo, mute and hide where it has them. Drawn as icons in the track header, and with
  their names in the header's popover, which is where they are on a phone.
-->
<script lang="ts">
  import type { Track } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { Eye, EyeOff, Headphones, Lock, LockOpen } from './trackIcons';

  let {
    track,
    controller,
    named = false,
  }: { track: Track; controller: TimelineController; named?: boolean } = $props();
  const shape = $derived(named ? 'btn-sm' : 'btn-sm btn-icon btn-ghost');
</script>

<button
  type="button"
  class={shape}
  aria-pressed={!!track.locked}
  aria-label="Lock {track.name}"
  title={track.locked ? 'Locked: no edit changes its clips' : 'Lock the track'}
  disabled={controller.busy}
  onclick={() => controller.toggleTrack(track, 'locked')}
>
  {#if track.locked}<Lock size={16} class="shrink-0" />{:else}<LockOpen
      size={16}
      class="shrink-0"
    />{/if}
  {#if named}Lock{/if}
</button>
{#if track.kind !== 'caption'}
  <button
    type="button"
    class={shape}
    aria-pressed={!!track.solo}
    aria-label="Solo {track.name}"
    title="Solo: hear only the soloed tracks"
    disabled={controller.busy}
    onclick={() => controller.toggleTrack(track, 'solo')}
  >
    <Headphones size={16} class="shrink-0" />
    {#if named}Solo{/if}
  </button>
  <button
    type="button"
    class={shape}
    aria-pressed={track.muted}
    aria-label="Mute {track.name}"
    disabled={controller.busy}
    onclick={() => controller.toggleTrack(track, 'muted')}
  >
    <Icon name={track.muted ? 'volume-x' : 'volume-2'} />
    {#if named}Mute{/if}
  </button>
{/if}
{#if track.kind !== 'audio'}
  <button
    type="button"
    class={shape}
    aria-pressed={track.hidden}
    aria-label="Hide {track.name}"
    title={track.hidden ? 'Hidden: the picture does not show it' : 'Hide the track'}
    disabled={controller.busy}
    onclick={() => controller.toggleTrack(track, 'hidden')}
  >
    {#if track.hidden}<EyeOff size={16} class="shrink-0" />{:else}<Eye
        size={16}
        class="shrink-0"
      />{/if}
    {#if named}Hide{/if}
  </button>
{/if}
