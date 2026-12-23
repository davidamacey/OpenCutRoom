<!-- A clip's level, fades, level keyframes, ducking and clean-up, and the loudness of the whole video. -->
<script lang="ts">
  import { findEffect, LOUDNESS_PARAMS, paramValue, SOUND_DEFS } from '#lib/inspector/effects.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { dbFromGain, RANGES } from '#lib/inspector/numbers.js';
  import {
    clearLevelKeyOps,
    effectOps,
    fadeOps,
    levelAt,
    levelKeyOps,
    mixLoudnessOps,
    muteOps,
    volumeOps,
  } from '#lib/inspector/ops.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import EffectList from './EffectList.svelte';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed | null } = $props();

  let duckDb = $state(RANGES.duckDb.fallback);

  const clip = $derived(placed?.clip);
  const time = $derived(clip ? inspector.localTime(clip.id) : null);
  const clipLoudness = $derived(clip ? findEffect(clip.effects, 'loudnorm') : undefined);
  const mixLoudness = $derived(findEffect(inspector.timeline.base?.audioEffects ?? [], 'loudnorm'));
  const target = (params: Record<string, unknown> | undefined) =>
    Number(params?.i ?? RANGES.loudness.fallback);

  const setEffect = (id: string, type: string, change: Record<string, unknown> | null) =>
    void inspector.apply(
      (t) => effectOps(t, id, type, change),
      change ? `Set ${type}` : `Remove ${type}`
    );
  const setMix = (lufs: number | null, more?: Record<string, number>) =>
    void inspector.apply((t) => mixLoudnessOps(t, lufs, more), 'Set the video’s loudness');
</script>

{#if clip}
  <div class="flex flex-col gap-3">
    <NumberField
      label="Volume (dB)"
      range={RANGES.volumeDb}
      value={dbFromGain(clip.volume)}
      onchange={(db) => void inspector.apply((t) => volumeOps(t, clip.id, db), 'Set volume')}
    />
    <Toggle
      label="Mute"
      checked={clip.volume === 0}
      onchange={(muted) =>
        void inspector.apply((t) => muteOps(t, clip.id, muted), muted ? 'Mute' : 'Unmute')}
    />
    <div class="grid grid-cols-2 gap-2">
      <NumberField
        label="Fade in (s)"
        range={RANGES.fade}
        slider={false}
        value={clip.audioFadeIn}
        onchange={(s) =>
          void inspector.apply((t) => fadeOps(t, clip.id, 'audioFadeIn', s), 'Fade sound in')}
      />
      <NumberField
        label="Fade out (s)"
        range={RANGES.fade}
        slider={false}
        value={clip.audioFadeOut}
        onchange={(s) =>
          void inspector.apply((t) => fadeOps(t, clip.id, 'audioFadeOut', s), 'Fade sound out')}
      />
    </div>
    <Toggle
      label="Level this clip to a loudness"
      checked={!!clipLoudness}
      onchange={(on) => setEffect(clip.id, 'loudnorm', on ? { i: RANGES.loudness.fallback } : null)}
    />
    {#if clipLoudness}
      <NumberField
        label="Clip loudness (LUFS)"
        range={RANGES.loudness}
        value={target(clipLoudness.params)}
        onchange={(i) => setEffect(clip.id, 'loudnorm', { i })}
      />
      {#each LOUDNESS_PARAMS as param (param.key)}
        <NumberField
          label="{param.label}, this clip"
          range={param}
          slider={false}
          value={paramValue(clipLoudness, param)}
          onchange={(v) => setEffect(clip.id, 'loudnorm', { [param.key]: v })}
        />
      {/each}
    {/if}

    <Group title="Level over time">
      {#if time === null}
        <p class="text-meta text-fg-2">Move the playhead over the clip to set a level there.</p>
      {:else}
        <NumberField
          label="Level at the playhead (dB, on top of the volume)"
          range={RANGES.levelDb}
          slider={false}
          value={levelAt(clip, time)}
          onchange={(db) =>
            void inspector.apply((t) => levelKeyOps(t, clip.id, time, db), 'Set a level key')}
        />
        <button
          type="button"
          class="btn-sm self-start"
          onclick={() =>
            void inspector.apply(
              (t) => levelKeyOps(t, clip.id, time, levelAt(clip, time)),
              'Add a level key'
            )}
        >
          Add a key here
        </button>
      {/if}
      <KeyList
        label="Level keys"
        keys={(clip.volumeKeyframes ?? []).map((k) => ({ time: k.time, text: `${k.db} dB` }))}
        onremove={(at) =>
          void inspector.apply((t) => levelKeyOps(t, clip.id, at, null), 'Remove a level key')}
      />
      {#if clip.volumeKeyframes?.length}
        <button
          type="button"
          class="btn-sm self-start"
          onclick={() =>
            void inspector.apply((t) => clearLevelKeyOps(t, clip.id), 'Remove level keys')}
        >
          Remove all
        </button>
      {/if}
    </Group>

    <Group title="Duck under speech">
      <NumberField
        label="Dip by (dB)"
        range={RANGES.duckDb}
        value={duckDb}
        onchange={(v) => (duckDb = v)}
      />
      <button
        type="button"
        class="btn self-start"
        aria-busy={inspector.ducking}
        disabled={inspector.ducking}
        onclick={() => void inspector.duck(clip.id, duckDb)}
      >
        {inspector.ducking ? 'Reading the speech' : 'Duck under speech'}
      </button>
      <p class="text-meta text-fg-2">
        Replaces the clip’s level keys with dips wherever someone else speaks.
      </p>
    </Group>

    <Group title="Clean-up and sound effects" open>
      <EffectList
        effects={clip.effects}
        defs={SOUND_DEFS}
        sound
        setElsewhere={['loudnorm']}
        onset={(type, change) => setEffect(clip.id, type, change)}
      />
    </Group>
  </div>
{:else}
  <p class="text-meta text-fg-2">Select a clip with sound to set its level and effects.</p>
{/if}

<Group title="Whole video" open={!clip}>
  <Toggle
    label="Level the whole video to a loudness"
    checked={!!mixLoudness}
    onchange={(on) => setMix(on ? RANGES.loudness.fallback : null)}
  />
  {#if mixLoudness}
    <NumberField
      label="Video loudness (LUFS)"
      range={RANGES.loudness}
      value={target(mixLoudness.params)}
      onchange={(i) => setMix(i)}
    />
    {#each LOUDNESS_PARAMS as param (param.key)}
      <NumberField
        label={param.label}
        range={param}
        slider={false}
        value={paramValue(mixLoudness, param)}
        onchange={(v) => setMix(target(mixLoudness.params), { [param.key]: v })}
      />
    {/each}
    <p class="text-meta text-fg-3">
      The export measures the whole video and applies one gain, so the loudness range only counts
      when it cannot be measured.
    </p>
  {/if}
</Group>
