<!-- The mask a clip wears: what it is used for, its edge, and how much of the clip it covers. -->
<script lang="ts">
  import { clipEnd, type MediaClip, type SubjectMask } from '@scarlet/timeline';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { formatTimestamp } from '#lib/format.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import type { NumberSpec } from '#lib/inspector/numbers.js';
  import { clipOps } from '#lib/inspector/ops.js';
  import { covered } from '#lib/masks/time.js';
  import NumberField from '../inspector/NumberField.svelte';
  import Toggle from '../inspector/Toggle.svelte';

  let { inspector, clip, mask }: { inspector: Inspector; clip: MediaClip; mask: SubjectMask } =
    $props();

  // Bounds from SubjectMask in Scarlet's timelineSchema.ts (engine/patches), in percent of the picture's shorter side.
  const FEATHER: NumberSpec = { min: 0, max: 10, step: 0.1, fallback: 0 };
  const GROW: NumberSpec = { min: -5, max: 5, step: 0.1, fallback: 0 };
  const share = (percent: number) => Number((percent / 100).toFixed(4));

  const uses: Record<string, Pick<SubjectMask, 'use' | 'invert'>> = {
    cutout: { use: 'cutout', invert: false },
    inside: { use: 'effects', invert: false },
    outside: { use: 'effects', invert: true },
  };
  const use = $derived(mask.use === 'cutout' ? 'cutout' : mask.invert ? 'outside' : 'inside');

  const length = $derived(clipEnd(clip) - clip.timelineIn);
  const cover = $derived.by(() => {
    const seconds = inspector.timeline.media.get(mask.mediaId)?.duration;
    const fps = inspector.session.project?.settings.fps ?? 30;
    return seconds ? covered(clip, mask.sourceStart, seconds, fps) : null;
  });

  const set = (change: Partial<SubjectMask> | null, description: string) =>
    void inspector.apply(
      (t) =>
        clipOps(t, clip.id, ({ subjectMask }) => ({
          subjectMask: change && subjectMask ? { ...subjectMask, ...change } : undefined,
        })),
      description
    );
</script>

<Segmented
  label="Use it to"
  showLabel
  options={[
    { value: 'cutout', label: 'Cut out' },
    { value: 'inside', label: 'Blur or grade this' },
    { value: 'outside', label: 'Blur or grade the rest' },
  ]}
  value={use}
  onchange={(value) => value !== use && set(uses[value]!, 'Use the subject mask')}
/>
{#if mask.use === 'cutout'}
  <Toggle
    label="Invert"
    checked={mask.invert}
    onchange={(invert) => set({ invert }, 'Invert the subject mask')}
  />
{:else if !clip.effects.some((e) => e.enabled)}
  <p class="text-meta text-fg-2">
    The clip has no effect yet. Add a blur or a grade under Colour and picture effects.
  </p>
{/if}
<NumberField
  label="Soft edge (%)"
  range={FEATHER}
  value={mask.feather * 100}
  onchange={(percent) => set({ feather: share(percent) }, 'Soften the subject mask')}
/>
<NumberField
  label="Grow or shrink (%)"
  range={GROW}
  value={mask.grow * 100}
  onchange={(percent) => set({ grow: share(percent) }, 'Resize the subject mask')}
/>
{#if cover}
  <div>
    <div class="relative h-1.5 overflow-hidden rounded-chip bg-surface-3" aria-hidden="true">
      <div
        class="absolute inset-y-0 bg-accent"
        style:left="{cover.from * 100}%"
        style:width="{(cover.to - cover.from) * 100}%"
      ></div>
    </div>
    <p class="mt-1 text-meta {cover.whole ? 'text-fg-2' : 'text-warn-text'}">
      {#if cover.whole}
        The mask covers the whole clip.
      {:else}
        The mask covers {formatTimestamp(cover.from * length)} to {formatTimestamp(
          cover.to * length
        )} of the clip. Follow the subject through the rest with Fix from here.
      {/if}
    </p>
  </div>
{/if}
<button
  type="button"
  class="btn-sm self-start"
  onclick={() => set(null, 'Remove the subject mask')}
>
  Remove the mask
</button>
