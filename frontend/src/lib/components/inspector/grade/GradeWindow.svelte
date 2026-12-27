<!--
  The window that limits a correction to part of the picture: a box or an ellipse, still or tracked. Tracking is the
  assistant's work and comes back for review.
-->
<script lang="ts">
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import {
    LIMITS,
    setBox,
    setMask,
    stopTracking,
    withMask,
    withoutMask,
  } from '#lib/inspector/grade.js';
  import { fromPercent, RANGES, toPercent } from '#lib/inspector/numbers.js';
  import NumberField from '../NumberField.svelte';
  import Toggle from '../Toggle.svelte';
  import GradeSlider from './GradeSlider.svelte';
  import type { Change, GradeControls } from './types.js';

  let {
    grade,
    edit,
    commit,
    sourceTime,
    ontrack,
  }: GradeControls & {
    /** The camera's second under the playhead, or null while the playhead is off the clip. */
    sourceTime: number | null;
    /** Undefined when this clip cannot be tracked now. */
    ontrack: (() => void) | undefined;
  } = $props();

  const mask = $derived(grade.mask);
  const keys = $derived(mask?.keyframes);
  const save = (change: Change) => commit(change, 'Grade: window');
  const EDGES = ['Left', 'Top', 'Right', 'Bottom'];
  const FEATHER = {
    ...RANGES.percent,
    fallback: toPercent(LIMITS.feather.fallback),
  };
</script>

<Toggle
  label="Limit to a window"
  checked={!!mask}
  onchange={(on) => save(on ? withMask : withoutMask)}
/>
{#if mask}
  <Segmented
    label="Window shape"
    options={[
      { value: 'ellipse', label: 'Ellipse' },
      { value: 'rect', label: 'Rectangle' },
    ]}
    value={mask.shape ?? 'ellipse'}
    onchange={(shape) => save((g) => setMask(g, { shape: shape as 'ellipse' | 'rect' }))}
  />
  {#if keys?.length}
    <p class="text-meta text-fg-2">
      Tracked: {keys.length} keys, source seconds {keys[0]!.time} to {keys[keys.length - 1]!.time}.
    </p>
    <button
      type="button"
      class="btn-sm self-start"
      disabled={sourceTime === null}
      onclick={() => sourceTime !== null && save((g) => stopTracking(g, sourceTime))}
    >
      Stop tracking, keep this box
    </button>
  {:else if mask.box}
    <div class="grid grid-cols-2 gap-2">
      {#each EDGES as edge, i (edge)}
        <NumberField
          label="{edge} (%)"
          range={RANGES.percent}
          slider={false}
          value={toPercent(mask.box[i]!)}
          onchange={(v) => save((g) => setBox(g, i as 0 | 1 | 2 | 3, fromPercent(v)))}
        />
      {/each}
    </div>
  {/if}
  <GradeSlider
    label="Feather (%)"
    range={FEATHER}
    value={toPercent(mask.feather ?? LIMITS.feather.fallback)}
    write={(g, v) => setMask(g, { feather: fromPercent(v) })}
    {edit}
    {commit}
  />
  <Toggle
    label="Grade outside the window"
    checked={!!mask.invert}
    onchange={(invert) => save((g) => setMask(g, { invert }))}
  />
  <button type="button" class="btn-sm self-start" disabled={!ontrack} onclick={ontrack}>
    Track with the assistant
  </button>
  <p class="text-meta text-fg-3">
    Put the box on the subject with the playhead there. The tracked window comes back as a change to
    review.
  </p>
{/if}
