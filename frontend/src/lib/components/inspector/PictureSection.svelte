<!-- Everything about a clip's picture. -->
<script lang="ts">
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { clipOps } from '#lib/inspector/ops.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import LookGroup from './LookGroup.svelte';
  import MaskGroup from './MaskGroup.svelte';
  import MotionGroup from './MotionGroup.svelte';
  import SpeedGroup from './SpeedGroup.svelte';
  import SubjectMask from './SubjectMask.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed | null } = $props();
</script>

{#if placed}
  <div class="flex flex-col gap-3">
    <Toggle
      label="Clip is on"
      checked={placed.clip.enabled}
      onchange={(enabled) =>
        void inspector.apply(
          (t) => clipOps(t, placed.clip.id, () => ({ enabled })),
          enabled ? 'Turn a clip on' : 'Turn a clip off'
        )}
    />
    <MotionGroup {inspector} {placed} />
    <LookGroup {inspector} {placed} />
    <SpeedGroup {inspector} {placed} />
    <MaskGroup {inspector} {placed} />
    <SubjectMask {inspector} {placed} />
  </div>
{:else}
  <p class="text-meta text-fg-2">Select a picture clip on a video track.</p>
{/if}
