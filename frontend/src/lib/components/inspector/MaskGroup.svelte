<!--
  The clip's mask: a wipe line, a circle or a rectangle that shows part of the picture, and the keyframes that move it.
-->
<script lang="ts">
  import { ClipMask, EASE_PRESETS, MaskShape } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import {
    maskAt,
    maskKeyOps,
    maskKeys,
    removeMaskKeyOps,
    withoutMaskKeys,
  } from '#lib/inspector/keys.js';
  import type { NumberSpec } from '#lib/inspector/numbers.js';
  import { keyEaseOps, lookOps } from '#lib/inspector/ops.js';
  import type { LookClip, Placed } from '#lib/inspector/targets.js';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> } = $props();

  const clip = $derived(placed.clip);
  const mask = $derived(clip.mask);
  const time = $derived(inspector.localTime(clip.id));
  const keys = $derived(maskKeys(clip));
  const now = $derived(keys.length ? maskAt(clip, time ?? 0) : mask);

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

  // Keys hold one shape's settings, so they go with the shape.
  const set = (next: ClipMask | undefined) =>
    void inspector.apply(
      (t) =>
        lookOps(t, clip.id, () => ({
          mask: next,
          ...(keys.length && next?.shape !== mask?.shape && { keyframes: withoutMaskKeys(clip) }),
        })),
      next ? 'Set the mask' : 'Remove the mask'
    );

  /** A setting of a mask that moves is a key at the playhead. */
  function change(key: Field['key'], value: number) {
    if (!keys.length) return set({ ...mask!, [key]: value });
    if (time === null) return;
    void inspector.apply((t) => maskKeyOps(t, clip.id, time, { [key]: value }), 'Set a mask key');
  }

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
        value={now?.[f.key] ?? f.fallback}
        disabled={!!keys.length && time === null}
        onchange={(v) => change(f.key, v)}
      />
    {/each}
    <Toggle
      label="Show the other side"
      checked={mask.invert}
      onchange={(invert) => set({ ...mask, invert })}
    />
    <button
      type="button"
      class="btn-sm self-start"
      disabled={time === null}
      onclick={() =>
        time !== null &&
        void inspector.apply((t) => maskKeyOps(t, clip.id, time), 'Add a mask key')}
    >
      Add a mask key here
    </button>
    <KeyList
      label="Mask keys"
      keys={keys.map((k) => ({ time: k.time, ease: k.ease, text: 'mask' }))}
      eases={EASE_PRESETS}
      onremove={(at) =>
        void inspector.apply((t) => removeMaskKeyOps(t, clip.id, at), 'Remove a mask key')}
      onease={(at, ease) =>
        void inspector.apply((t) => keyEaseOps(t, clip.id, at, ease), 'Change a curve')}
    />
  {/if}
</Group>
