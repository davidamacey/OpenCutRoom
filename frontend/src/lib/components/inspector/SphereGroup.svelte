<!-- Where the camera looks inside a 360° recording: turn, tilt and width of view, still or moving by keys. -->
<script lang="ts">
  import { clipDuration, EASE_PRESETS, type MediaClip, type MediaAsset } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import {
    is360,
    moveViewKeyOps,
    removeViewKeyOps,
    removeViewOps,
    setViewOps,
    viewAt,
    viewEaseOps,
    viewKeyOps,
    viewKeys,
  } from '#lib/inspector/sphere.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';

  let {
    inspector,
    placed,
    asset,
  }: { inspector: Inspector; placed: Placed<MediaClip>; asset: MediaAsset } = $props();

  const clip = $derived(placed.clip);
  const time = $derived(inspector.localTime(clip.id));
  const keys = $derived(viewKeys(clip));
  // Off the clip this is the view at its near end, shown but not to be changed once it moves.
  const view = $derived(
    viewAt(
      clip,
      Math.min(clipDuration(clip), Math.max(0, inspector.session.playhead - clip.timelineIn))
    )
  );
  const locked = $derived(!!keys.length && time === null);

  const fields = [
    { key: 'yaw', label: 'Left and right (degrees)', range: RANGES.sphereTurn },
    { key: 'pitch', label: 'Up and down (degrees)', range: RANGES.spherePitch },
    { key: 'roll', label: 'Tilt (degrees)', range: RANGES.sphereTurn },
    { key: 'fov', label: 'Field of view (degrees)', range: RANGES.sphereFov },
  ] as const;

  const degrees = (value: number) => `${Math.round(value)}°`;
</script>

<Group title="360° view" open={is360(asset)}>
  {#if !is360(asset) && !clip.sphericalCamera}
    <p class="text-meta text-fg-2">
      This file is twice as wide as it is high, but it was not marked as 360° when it was added.
      Setting a view reads it again.
    </p>
  {/if}
  {#each fields as field (field.key)}
    <NumberField
      label={field.label}
      range={field.range}
      value={view[field.key]}
      disabled={locked}
      onchange={(v) =>
        void inspector.apply(
          (t) => setViewOps(t, clip.id, { [field.key]: v }, time ?? 0),
          'Set the 360° view'
        )}
    />
  {/each}
  <p class="text-meta text-fg-2">To the right and up are above 0.</p>
  {#if locked}
    <p class="text-meta text-fg-2">
      This view moves by keyframes. Put the playhead on the clip to change it.
    </p>
  {/if}
  <div class="flex flex-wrap gap-2">
    <button
      type="button"
      class="btn-sm"
      disabled={time === null}
      onclick={() =>
        time !== null &&
        void inspector.apply((t) => viewKeyOps(t, clip.id, time), 'Add a 360° view key')}
    >
      Add a view key here
    </button>
    <button
      type="button"
      class="btn-sm"
      disabled={!clip.sphericalCamera}
      onclick={() =>
        void inspector.apply((t) => removeViewOps(t, clip.id), 'Show the flat panorama')}
    >
      Show the flat panorama
    </button>
  </div>
  <KeyList
    label="360° view keys"
    keys={keys.map((k) => ({
      time: k.time,
      ease: k.ease,
      text: `${degrees(k.yaw)}, ${degrees(k.pitch)}, ${degrees(k.fov)} wide`,
    }))}
    eases={EASE_PRESETS}
    onremove={(at) =>
      void inspector.apply((t) => removeViewKeyOps(t, clip.id, at), 'Remove a 360° view key')}
    onease={(at, ease) =>
      void inspector.apply((t) => viewEaseOps(t, clip.id, at, ease), 'Change a curve')}
    onmove={time === null
      ? undefined
      : (from) =>
          void inspector.apply(
            (t) => moveViewKeyOps(t, clip.id, from, time),
            'Move a 360° view key'
          )}
  />
</Group>
