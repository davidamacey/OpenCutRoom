<!-- Where the picture sits on the canvas: place, size, angle, flips, crop and the keyframes that move it. -->
<script lang="ts">
  import { EASE_PRESETS } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import { maskKeys } from '#lib/inspector/keys.js';
  import {
    cropKeyed,
    keyEaseOps,
    lookOps,
    motionKeyOps,
    motionKeys,
    poseAt,
    type Pose,
    removeMotionKeyOps,
    transformOf,
    transformOps,
    type Motion,
  } from '#lib/inspector/ops.js';
  import type { LookClip, Placed } from '#lib/inspector/targets.js';
  import { fillScale } from '#lib/inspector/frame.js';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> } = $props();

  const clip = $derived(placed.clip);
  const time = $derived(inspector.localTime(clip.id));
  const still = $derived(transformOf(clip));
  const pose = $derived(poseAt(clip, time ?? 0));
  /** An adjustment clip moves what is under it: that already fills the frame, and has no edge to still. */
  const footage = $derived(clip.kind === 'media' ? clip : null);
  const fill = $derived(
    footage
      ? fillScale(
          inspector.session.project?.settings,
          inspector.timeline.media.get(footage.mediaId),
          still
        )
      : undefined
  );
  const keys = $derived(motionKeys(clip));
  const cropMoves = $derived(cropKeyed(clip));
  // With keyframes, a change of place lands on the playhead, so it needs the playhead on the clip.
  const locked = $derived(!!keys.length && time === null);

  /** The mask's keys share the list; a reset of the position leaves them. */
  function reset() {
    void inspector.apply(
      (t) =>
        lookOps(t, clip.id, () => {
          const mask = maskKeys(clip).map((k) => ({ ...k, transform: {} }));
          return {
            transform: transformOf({ ...clip, transform: undefined }),
            keyframes: mask.length ? mask : undefined,
          };
        }),
      'Reset the position'
    );
  }

  const set = (change: Parameters<typeof transformOps>[2], description: string) =>
    void inspector.apply((t) => transformOps(t, clip.id, change, time ?? 0), description);

  const keyCrop = (at: number) => {
    const held = Object.fromEntries(crops.map((c) => [c.key, still[c.key]])) as Partial<Pose>;
    void inspector.apply((t) => motionKeyOps(t, clip.id, at, held), 'Key the crop');
  };

  const motions: { key: Motion; label: string; range: typeof RANGES.scale }[] = [
    { key: 'x', label: 'Across (canvas widths)', range: RANGES.position },
    { key: 'y', label: 'Down (canvas heights)', range: RANGES.position },
    { key: 'scale', label: 'Size', range: RANGES.scale },
    { key: 'rotation', label: 'Angle (degrees)', range: RANGES.rotation },
  ];
  const crops = [
    { key: 'cropLeft', label: 'Crop left' },
    { key: 'cropRight', label: 'Crop right' },
    { key: 'cropTop', label: 'Crop top' },
    { key: 'cropBottom', label: 'Crop bottom' },
  ] as const;
</script>

<Group title="Position and crop" open>
  {#each motions as motion (motion.key)}
    <NumberField
      label={motion.label}
      range={motion.range}
      value={pose[motion.key]}
      disabled={locked}
      onchange={(v) => set({ [motion.key]: v }, `Set ${motion.key}`)}
    />
  {/each}
  {#if locked}
    <p class="text-meta text-fg-2">
      This clip moves by keyframes. Put the playhead on it to change them.
    </p>
  {/if}
  <div class="flex flex-wrap gap-2">
    {#if footage}
      <button
        type="button"
        class="btn-sm"
        disabled={!fill || locked}
        onclick={() => fill && set({ scale: fill, x: 0, y: 0 }, 'Fill the frame')}
      >
        Fill the frame
      </button>
    {/if}
    <button type="button" class="btn-sm" disabled={!clip.transform && !keys.length} onclick={reset}>
      Reset
    </button>
  </div>
  {#if footage}
    <div class="flex flex-wrap gap-x-4">
      <Toggle
        label="Mirror"
        checked={!!still.flipX}
        onchange={(flipX) => set({ flipX }, 'Mirror')}
      />
      <Toggle
        label="Upside down"
        checked={!!still.flipY}
        onchange={(flipY) => set({ flipY }, 'Flip')}
      />
    </div>
  {/if}
  <div class="grid grid-cols-2 gap-2">
    {#each crops as crop (crop.key)}
      <NumberField
        label={crop.label}
        range={RANGES.crop}
        slider={false}
        value={cropMoves ? pose[crop.key] : still[crop.key]}
        disabled={cropMoves && time === null}
        onchange={(v) => set({ [crop.key]: v }, 'Crop')}
      />
    {/each}
  </div>
  {#if keys.length && !cropMoves}
    <button
      type="button"
      class="btn-sm self-start"
      disabled={time === null}
      onclick={() => time !== null && keyCrop(time)}
    >
      Key the crop here
    </button>
  {/if}
  {#if footage}
    <NumberField
      label="Rounded corners"
      range={RANGES.corner}
      value={still.cornerRadius ?? 0}
      onchange={(cornerRadius) => set({ cornerRadius }, 'Round the corners')}
    />
  {/if}

  <button
    type="button"
    class="btn-sm self-start"
    disabled={time === null}
    onclick={() =>
      time !== null &&
      void inspector.apply((t) => motionKeyOps(t, clip.id, time), 'Add a keyframe')}
  >
    Add a keyframe here
  </button>
  <KeyList
    label="Position keys"
    keys={keys.map((k) => ({
      time: k.time,
      ease: k.ease,
      text: `size ${k.transform.scale ?? still.scale}`,
    }))}
    eases={EASE_PRESETS}
    onremove={(at) =>
      void inspector.apply((t) => removeMotionKeyOps(t, clip.id, at), 'Remove a keyframe')}
    onease={(at, ease) =>
      void inspector.apply((t) => keyEaseOps(t, clip.id, at, ease), 'Change a curve')}
  />
</Group>
