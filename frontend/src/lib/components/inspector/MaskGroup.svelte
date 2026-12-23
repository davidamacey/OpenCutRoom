<!-- The clip's mask: a wipe line, a circle or a rectangle that shows part of the picture. -->
<script lang="ts">
  import { ClipMask, MaskShape } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import type { NumberSpec } from '#lib/inspector/numbers.js';
  import { clipOps } from '#lib/inspector/ops.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import Group from './Group.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed } = $props();

  const clip = $derived(placed.clip);
  const mask = $derived(clip.mask);

  type Key =
    'progress' | 'angle' | 'centerX' | 'centerY' | 'radius' | 'x' | 'y' | 'width' | 'height';
  interface Field extends NumberSpec {
    key: Key | 'cornerRadius' | 'feather';
    label: string;
  }
  const field = (
    key: Field['key'],
    label: string,
    min: number,
    max: number,
    fallback: number,
    step = 0.01
  ): Field => ({ key, label, min, max, step, fallback });

  // Bounds from ClipMask in Scarlet's timelineSchema.ts.
  const fields: Record<string, Field[]> = {
    linear: [
      field('progress', 'Shown', 0, 1, 0.5),
      field('angle', 'Angle (degrees)', -360, 360, 0, 1),
    ],
    circle: [
      field('centerX', 'Centre across', -0.5, 1.5, 0.5),
      field('centerY', 'Centre down', -0.5, 1.5, 0.5),
      field('radius', 'Radius', 0, 2, 0.5),
    ],
    rect: [
      field('x', 'Centre across', -0.5, 1.5, 0.5),
      field('y', 'Centre down', -0.5, 1.5, 0.5),
      field('width', 'Width', 0, 2, 0.5),
      field('height', 'Height', 0, 2, 0.5),
      field('cornerRadius', 'Rounded corners', 0, 0.5, 0),
    ],
  };
  const feather = field('feather', 'Soft edge', 0, 0.5, 0);

  const set = (next: ClipMask | undefined) =>
    void inspector.apply(
      (t) => clipOps(t, clip.id, () => ({ mask: next })),
      next ? 'Set the mask' : 'Remove the mask'
    );

  function choose(shape: string) {
    if (!shape) return set(undefined);
    const parsed = MaskShape.parse(shape);
    const start = Object.fromEntries(fields[parsed]!.map((f) => [f.key, f.fallback]));
    set(ClipMask.parse({ shape: parsed, ...start }));
  }
</script>

<Group title="Mask">
  <label>
    <span class="label">Shape</span>
    <select
      class="select"
      value={mask?.shape ?? ''}
      onchange={(e) => choose(e.currentTarget.value)}
    >
      <option value="">None</option>
      {#each MaskShape.options as shape (shape)}<option value={shape}>{shape}</option>{/each}
    </select>
  </label>
  {#if mask}
    {#each [...fields[mask.shape]!, feather] as f (f.key)}
      <NumberField
        label={f.label}
        range={f}
        value={mask[f.key] ?? f.fallback}
        onchange={(v) => set({ ...mask, [f.key]: v })}
      />
    {/each}
    <Toggle
      label="Show the other side"
      checked={mask.invert}
      onchange={(invert) => set({ ...mask, invert })}
    />
  {/if}
</Group>
