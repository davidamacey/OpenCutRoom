<!-- Changes to one range of hues each: turn them, saturate them or brighten them. -->
<script lang="ts">
  import {
    addBand,
    LIMITS,
    MAX_BANDS,
    removeBand,
    setBand,
    type HueBand,
  } from '#lib/inspector/grade.js';
  import GradeSlider from './GradeSlider.svelte';
  import type { GradeControls } from './types.js';

  let { grade, edit, commit }: GradeControls = $props();

  const CONTROLS: [keyof HueBand, string, keyof typeof LIMITS][] = [
    ['hue', 'hue', 'bandHue'],
    ['width', 'half-width', 'bandWidth'],
    ['shift', 'shift', 'bandShift'],
    ['saturation', 'saturation', 'bandSaturation'],
    ['luminance', 'luminance', 'bandLuminance'],
    ['softness', 'softness', 'bandSoftness'],
  ];
</script>

{#each grade.hues ?? [] as band, i (i)}
  <fieldset class="flex flex-col gap-2 border-b pb-3">
    <legend class="label">
      <span
        class="mr-1 inline-block size-3 rounded-full align-middle"
        style:background="hsl({band.hue} 80% 55%)"
      ></span>
      Band {i + 1}
    </legend>
    {#each CONTROLS as [key, word, limit] (key)}
      <GradeSlider
        label="Band {i + 1} {word}"
        range={LIMITS[limit]}
        value={band[key] ?? LIMITS[limit].fallback}
        write={(g, v) => setBand(g, i, { [key]: v })}
        {edit}
        {commit}
      />
    {/each}
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() => commit((g) => removeBand(g, i), 'Grade: remove a hue band')}
    >
      Remove band {i + 1}
    </button>
  </fieldset>
{/each}
<button
  type="button"
  class="btn-sm self-start"
  disabled={(grade.hues?.length ?? 0) >= MAX_BANDS}
  onclick={() => commit(addBand, 'Grade: add a hue band')}
>
  Add a hue band
</button>
