<!-- Everything about a clip's picture. -->
<script lang="ts">
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { lookOps } from '#lib/inspector/ops.js';
  import { isMedia, type LookClip, type Placed } from '#lib/inspector/targets.js';
  import LookGroup from './LookGroup.svelte';
  import MaskGroup from './MaskGroup.svelte';
  import MotionGroup from './MotionGroup.svelte';
  import SpeedGroup from './SpeedGroup.svelte';
  import SubjectMask from './SubjectMask.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> | null } = $props();
</script>

{#if placed}
  <div class="flex flex-col gap-3">
    <Toggle
      label="Clip is on"
      checked={placed.clip.enabled}
      onchange={(enabled) =>
        void inspector.apply(
          (t) => lookOps(t, placed.clip.id, () => ({ enabled })),
          enabled ? 'Turn a clip on' : 'Turn a clip off'
        )}
    />
    {#if isMedia(placed)}
      <MotionGroup {inspector} {placed} />
      <LookGroup {inspector} {placed} />
      <SpeedGroup {inspector} {placed} />
      <MaskGroup {inspector} {placed} />
      <SubjectMask {inspector} {placed} />
    {:else}
      <p class="text-meta text-fg-2">
        An adjustment clip has no picture. Its look is drawn over everything under it: the tracks
        below, for as long as it lasts. Captions and the tracks above keep theirs.
      </p>
      <LookGroup {inspector} {placed} />
    {/if}
  </div>
{:else}
  <p class="text-meta text-fg-2">Select a picture clip or an adjustment clip on a video track.</p>
{/if}
