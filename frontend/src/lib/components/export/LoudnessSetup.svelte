<!--
  The open mix's loudness target, where its files are made. Off, exports carry the sound as it was mixed. On, the
  engine measures the whole video and brings it to the target under a true peak ceiling (its `loudnorm`). It is saved
  as an edit of the mix, so it is the same setting as under Sound in the Clip panel.
-->
<script lang="ts">
  import type { Timeline } from '@scarlet/timeline';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { findEffect } from '#lib/inspector/effects.js';
  import { mixLoudnessOps } from '#lib/inspector/ops.js';
  import { saveOps } from '#lib/timeline/save.js';
  import { ONLINE_LUFS } from './platforms.js';

  let {
    projectId,
    timeline,
    onchange,
  }: {
    projectId: string;
    /** The open mix's saved timeline. */
    timeline: Timeline;
    /** The mix has a new version. */
    onchange: () => void;
  } = $props();

  const target = $derived(findEffect(timeline.audioEffects ?? [], 'loudnorm'));
  const on = $derived(!!target && target.enabled !== false);
  let working = $state(false);
  let failed = $state<string | null>(null);

  async function set(box: HTMLInputElement) {
    const wanted = box.checked;
    // The box shows what is saved; it moves when the new version has been read.
    box.checked = on;
    if (working) return;
    working = true;
    failed = null;
    try {
      const saved = await saveOps(
        engine,
        projectId,
        timeline.version,
        mixLoudnessOps(timeline, wanted ? ONLINE_LUFS : null),
        wanted ? 'Set the video’s loudness' : 'Export the sound as it is'
      );
      if (saved.ok) onchange();
      else failed = saved.message;
    } catch (e) {
      failed = engineError(e);
    } finally {
      working = false;
    }
  }
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="loudness-title">
  <h2 id="loudness-title" class="text-title font-semibold">Loudness</h2>
  <label class="flex items-center gap-2 text-body">
    <input
      type="checkbox"
      checked={on}
      aria-disabled={working}
      onchange={(e) => set(e.currentTarget)}
    />
    Level the whole video for online video ({ONLINE_LUFS} LUFS)
  </label>
  <p class="text-meta text-fg-2">
    {#if on}
      This mix is levelled to {target?.params.i ?? ONLINE_LUFS} LUFS, and its peaks are kept under full
      scale. Untick to export the sound as it is.
    {:else}
      This mix has no loudness target: exports carry the sound as it is, which may be quiet, or so
      loud that it clips.
    {/if}
  </p>
  {#if failed}
    <ErrorState message={failed} />
  {/if}
</section>
