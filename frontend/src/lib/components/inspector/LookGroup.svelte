<!-- How the picture looks: opacity, blending, fades, effects, a LUT, matching another clip's colour and grading. -->
<script lang="ts">
  import {
    BlendMode,
    clipEnd,
    EASE_PRESETS,
    opacityAt,
    type KeyframeEase,
  } from '@scarlet/timeline';
  import { findEffect, PICTURE_DEFS } from '#lib/inspector/effects.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { readableName } from '#lib/inspector/labels.js';
  import { fromPercent, RANGES, toPercent } from '#lib/inspector/numbers.js';
  import {
    clearOpacityKeyOps,
    clipOps,
    effectOps,
    fadeOps,
    lookOps,
    moveOpacityKeyOps,
    opacityKeyAt,
    opacityKeyOps,
  } from '#lib/inspector/ops.js';
  import { carries, fits, type LookClip, type Placed } from '#lib/inspector/targets.js';
  import { formatTimestamp } from '#lib/format.js';
  import EffectList from './EffectList.svelte';
  import GradePanel from './grade/GradePanel.svelte';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed<LookClip> } = $props();

  let reference = $state('');

  const clip = $derived(placed.clip);
  const adjusts = $derived(clip.kind === 'adjustment');
  /** An adjustment clip's opacity is how much of its look shows. */
  const amount = $derived(adjusts ? 'strength' : 'opacity');
  const time = $derived(inspector.localTime(clip.id));
  const lut = $derived(findEffect(clip.effects, 'lut'));
  const others = $derived(
    (inspector.timeline.base?.tracks ?? []).flatMap((track) =>
      track.clips.flatMap((other) =>
        other.kind === 'media' &&
        other.id !== clip.id &&
        fits({ clip: other, track }, 'picture', inspector.timeline.media)
          ? [other]
          : []
      )
    )
  );
  const chosen = $derived(others.find((c) => c.id === reference));

  const set = (change: Parameters<typeof clipOps>[2], description: string) =>
    void inspector.apply((t) => clipOps(t, clip.id, change), description);
  const setEffect = (type: string, change: Record<string, unknown> | null) =>
    void inspector.apply(
      (t) => effectOps(t, clip.id, type, change),
      change ? `Set ${type}` : `Remove ${type}`
    );

  const setKey = (at: number, opacity: number | null, description: string, ease?: KeyframeEase) =>
    void inspector.apply((t) => opacityKeyOps(t, clip.id, at, opacity, ease), description);

  function upload(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (file) void inspector.importLut(file);
  }
</script>

<Group title={adjusts ? 'Strength' : 'Opacity, blend and fades'}>
  <NumberField
    label={adjusts ? 'Strength (%)' : 'Opacity (%)'}
    range={RANGES.percent}
    value={toPercent(clip.opacity)}
    onchange={(percent) =>
      void inspector.apply(
        (t) => lookOps(t, clip.id, () => ({ opacity: fromPercent(percent) })),
        adjusts ? 'Set strength' : 'Set opacity'
      )}
  />
  {#if time === null}
    <p class="text-meta text-fg-2">Move the playhead over the clip to key its {amount} there.</p>
  {:else}
    <NumberField
      label={adjusts
        ? 'Strength key at the playhead (% of the strength)'
        : 'Opacity key at the playhead (% of the opacity)'}
      range={RANGES.percent}
      slider={false}
      value={toPercent(opacityKeyAt(clip, time))}
      onchange={(percent) => setKey(time, fromPercent(percent), 'Set an opacity key')}
    />
    <p class="text-meta text-fg-2">Shown at {toPercent(opacityAt(clip, time))}% here.</p>
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() => setKey(time, opacityKeyAt(clip, time), 'Add an opacity key')}
    >
      Add {adjusts ? 'a strength' : 'an opacity'} key here
    </button>
  {/if}
  <KeyList
    label={adjusts ? 'Strength keys' : 'Opacity keys'}
    keys={(clip.opacityKeyframes ?? []).map((k) => ({
      time: k.time,
      ease: k.ease,
      text: `${toPercent(k.opacity)}%`,
    }))}
    eases={EASE_PRESETS}
    onremove={(at) => setKey(at, null, 'Remove an opacity key')}
    onease={(at, ease) => {
      const key = clip.opacityKeyframes?.find((k) => k.time === at);
      if (key) setKey(at, key.opacity, 'Change a curve', ease);
    }}
    onmove={time === null
      ? undefined
      : (from) =>
          void inspector.apply(
            (t) => moveOpacityKeyOps(t, clip.id, from, time),
            'Move an opacity key'
          )}
  />
  {#if clip.opacityKeyframes?.length}
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() =>
        void inspector.apply((t) => clearOpacityKeyOps(t, clip.id), 'Remove opacity keys')}
    >
      Remove all {amount} keys
    </button>
  {/if}
  {#if clip.kind === 'media'}
    <label>
      <span class="label">Blend</span>
      <select
        class="select"
        value={clip.blendMode ?? 'normal'}
        onchange={(e) => {
          const mode = BlendMode.parse(e.currentTarget.value);
          set(() => ({ blendMode: mode === 'normal' ? undefined : mode }), 'Set the blend');
        }}
      >
        {#each BlendMode.options as mode (mode)}
          <option value={mode}>{readableName(mode)}</option>
        {/each}
      </select>
    </label>
    <div class="grid grid-cols-2 gap-2">
      <NumberField
        label="Picture fade in (s)"
        range={RANGES.fade}
        slider={false}
        value={clip.videoFadeIn}
        onchange={(s) =>
          void inspector.apply((t) => fadeOps(t, clip.id, 'videoFadeIn', s), 'Fade picture in')}
      />
      <NumberField
        label="Picture fade out (s)"
        range={RANGES.fade}
        slider={false}
        value={clip.videoFadeOut}
        onchange={(s) =>
          void inspector.apply((t) => fadeOps(t, clip.id, 'videoFadeOut', s), 'Fade picture out')}
      />
    </div>
  {/if}
</Group>

<Group title="Colour and picture effects">
  <label>
    <span class="label">LUT</span>
    <select
      class="select"
      value={String(lut?.params.file ?? '')}
      onchange={(e) => {
        const file = e.currentTarget.value;
        setEffect('lut', file ? { file, look: true } : null);
      }}
    >
      <option value="">None</option>
      {#each inspector.luts as item (item.id)}<option value={item.path}>{item.name}</option>{/each}
      {#if lut && !inspector.luts.some((l) => l.path === lut.params.file)}
        <option value={String(lut.params.file ?? '')}>{String(lut.params.file ?? 'Set')}</option>
      {/if}
    </select>
  </label>
  <label class="btn-sm file-target self-start">
    Add a LUT file
    <input type="file" class="sr-only" accept=".cube,.3dl" onchange={upload} />
  </label>

  <EffectList
    effects={clip.effects}
    defs={PICTURE_DEFS.filter((def) => carries(clip, def.type))}
    sound={false}
    setElsewhere={['lut', 'grade']}
    onset={setEffect}
    keying={{ inspector, clip }}
  />

  {#if !adjusts}
    <label>
      <span class="label">Match the colour of</span>
      <select class="select" bind:value={reference}>
        <option value="">Choose a clip</option>
        {#each others as other (other.id)}
          <option value={other.id}>
            {inspector.timeline.media.get(other.mediaId)?.name ?? other.id}, {formatTimestamp(
              other.timelineIn
            )} to {formatTimestamp(clipEnd(other))}
          </option>
        {/each}
      </select>
    </label>
    <button
      type="button"
      class="btn-sm self-start"
      disabled={!chosen}
      onclick={() => chosen && void inspector.matchColor(clip.id, chosen.id)}
    >
      Ask the assistant to match
    </button>
  {/if}
</Group>

<GradePanel {inspector} {placed} />
