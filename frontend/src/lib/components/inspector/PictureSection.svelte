<!-- Everything about a clip's picture. -->
<script lang="ts">
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { lookOps } from '#lib/inspector/ops.js';
  import { is360, mayBe360 } from '#lib/inspector/sphere.js';
  import { isMedia, type LookClip, type Placed } from '#lib/inspector/targets.js';
  import LookGroup from './LookGroup.svelte';
  import MaskGroup from './MaskGroup.svelte';
  import MotionGroup from './MotionGroup.svelte';
  import SpeedGroup from './SpeedGroup.svelte';
  import SphereGroup from './SphereGroup.svelte';
  import SubjectMask from './SubjectMask.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> | null } = $props();

  const asset = $derived(
    placed && isMedia(placed) ? inspector.timeline.media.get(placed.clip.mediaId) : undefined
  );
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
    {#if !isMedia(placed)}
      <p class="text-meta text-fg-2">
        An adjustment clip has no picture. It changes everything under it as one picture: the tracks
        below, for as long as it lasts. Captions and the tracks above stay as they are.
      </p>
    {/if}
    {#if asset && isMedia(placed) && (is360(asset) || mayBe360(asset) || placed.clip.sphericalCamera)}
      <SphereGroup {inspector} {placed} {asset} />
    {/if}
    <MotionGroup {inspector} {placed} />
    <LookGroup {inspector} {placed} />
    {#if isMedia(placed)}<SpeedGroup {inspector} {placed} />{/if}
    <MaskGroup {inspector} {placed} />
    {#if isMedia(placed)}<SubjectMask {inspector} {placed} />{/if}
  </div>
{:else}
  <p class="text-meta text-fg-2">Select a picture clip or an adjustment clip on a video track.</p>
{/if}
