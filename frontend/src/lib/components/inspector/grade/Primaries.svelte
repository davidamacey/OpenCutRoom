<!-- The corrections of one number each. -->
<script lang="ts">
  import { LIMITS, setScalar, type Scalar } from '#lib/inspector/grade.js';
  import GradeSlider from './GradeSlider.svelte';
  import type { GradeControls } from './types.js';

  let { grade, edit, commit }: GradeControls = $props();

  const CONTROLS: [Scalar, string][] = [
    ['exposure', 'Exposure (stops)'],
    ['warmth', 'Warmth'],
    ['tint', 'Tint'],
    ['contrast', 'Contrast'],
    ['saturation', 'Saturation'],
    ['shadowRolloff', 'Protect shadows'],
    ['mix', 'Strength'],
  ];
</script>

{#each CONTROLS as [key, label] (key)}
  <GradeSlider
    {label}
    range={LIMITS[key]}
    value={grade[key] ?? LIMITS[key].fallback}
    write={(g, v) => setScalar(g, key, v)}
    {edit}
    {commit}
  />
{/each}
