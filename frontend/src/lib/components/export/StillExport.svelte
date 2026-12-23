<!-- One frame of the cut as a picture, at the video's own size. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { parseTimestamp } from '#lib/format.js';
  import { stillUrl } from './api.js';
  import { stillFrame } from './options.js';

  let {
    projectId,
    version,
    name,
    fps,
    duration,
    at,
  }: {
    projectId: string;
    version: string;
    name: string;
    fps: number;
    /** Seconds. */
    duration: number;
    at: string;
  } = $props();

  let typed = $state(untrack(() => at));
  const frame = $derived.by(() => {
    const time = parseTimestamp(typed);
    return time === null ? null : stillFrame(time, fps, duration);
  });
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="still-title">
  <h2 id="still-title" class="text-title font-semibold">Still picture (PNG)</h2>
  <label>
    <span class="label">At</span>
    <input class="input" bind:value={typed} />
  </label>
  {#if frame === null}
    <p class="text-meta text-danger-text" role="alert">Write the time as 83.4 or 1:23.4.</p>
  {:else}
    <a
      class="btn self-start"
      href={stillUrl(projectId, version, frame)}
      download="{name}-{version}-frame-{frame}.png"
    >
      <Icon name="download" /> Save still
    </a>
  {/if}
</section>
