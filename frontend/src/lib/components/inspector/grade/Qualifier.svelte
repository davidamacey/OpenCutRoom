<!-- Which colours the correction reaches: by hue, saturation and brightness. -->
<script lang="ts">
  import { LIMITS, setQualifier, setRange, type RangeKey } from '#lib/inspector/grade.js';
  import NumberField from '../NumberField.svelte';
  import Toggle from '../Toggle.svelte';
  import GradeSlider from './GradeSlider.svelte';
  import type { Change, GradeControls } from './types.js';

  let { grade, edit, commit }: GradeControls = $props();

  const qualifier = $derived(grade.qualifier);
  const RANGES: [RangeKey, string][] = [
    ['saturation', 'Saturation'],
    ['luma', 'Brightness'],
  ];
  const END = { min: 0, max: 1, step: 0.01, fallback: 0 };
  const save = (change: Change) => commit(change, 'Grade: colour selection');
  const hueStart = { hue: LIMITS.qualifierHue.fallback, width: LIMITS.qualifierWidth.fallback };
</script>

<Toggle
  label="Select by colour or brightness"
  checked={!!qualifier}
  onchange={(on) => save((g) => setQualifier(g, on ? hueStart : null))}
/>
{#if qualifier}
  <Toggle
    label="By hue"
    checked={qualifier.hue !== undefined}
    onchange={(on) =>
      save((g) => setQualifier(g, on ? hueStart : { hue: undefined, width: undefined }))}
  />
  {#if qualifier.hue !== undefined}
    <GradeSlider
      label="Selected hue"
      range={LIMITS.qualifierHue}
      value={qualifier.hue}
      write={(g, hue) => setQualifier(g, { hue })}
      {edit}
      {commit}
    />
    <GradeSlider
      label="Selected half-width"
      range={LIMITS.qualifierWidth}
      value={qualifier.width!}
      write={(g, width) => setQualifier(g, { width })}
      {edit}
      {commit}
    />
  {/if}
  {#each RANGES as [key, word] (key)}
    {const range = $derived(qualifier[key])}
    <Toggle
      label="By {word.toLowerCase()}"
      checked={!!range}
      onchange={(on) => save((g) => setQualifier(g, { [key]: on ? [0, 1] : undefined }))}
    />
    {#if range}
      <div class="grid grid-cols-2 gap-2">
        {#each ['from', 'to'] as end, i (end)}
          <NumberField
            label="{word} {end}"
            range={END}
            slider={false}
            value={range[i]!}
            onchange={(v) => save((g) => setRange(g, key, i as 0 | 1, v))}
          />
        {/each}
      </div>
    {/if}
  {/each}
  <GradeSlider
    label="Selection softness"
    range={LIMITS.qualifierSoftness}
    value={qualifier.softness ?? LIMITS.qualifierSoftness.fallback}
    write={(g, softness) => setQualifier(g, { softness })}
    {edit}
    {commit}
  />
  <Toggle
    label="Select everything else"
    checked={!!qualifier.invert}
    onchange={(invert) => save((g) => setQualifier(g, { invert }))}
  />
{/if}
