<!--
  One effect setting that can move over its clip: its value at the playhead, a key there to add or take off, the keys
  before and after, and every key with its curve. While it has keys, a change of the value is a key at the playhead.
-->
<script lang="ts">
  import { clipDuration, EASE_PRESETS, type Effect, type KeyframeEase } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { EffectDef, EffectParam } from '#lib/inspector/effects.js';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { effectKeyOps, keyAt, moveEffectKeyOps, settingAt } from '#lib/inspector/ops.js';
  import type { LookClip } from '#lib/inspector/targets.js';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';

  let {
    inspector,
    clip,
    def,
    effect,
    param,
    onset,
  }: {
    inspector: Inspector;
    clip: LookClip;
    def: EffectDef;
    effect: Effect;
    param: EffectParam;
    onset: (type: string, change: Record<string, unknown>) => void;
  } = $props();

  const name = $derived(`${def.label} ${param.label}`);
  const spoken = $derived(name.toLowerCase());
  const keys = $derived(effect.keyframes?.[param.key] ?? []);
  const time = $derived(inspector.localTime(clip.id));
  // The playhead in the clip's seconds, on the clip or not: previous and next also lead onto it.
  const at = $derived(inspector.session.playhead - clip.timelineIn);
  // Off the clip this is the value at its near end, shown but not to be changed.
  const value = $derived(settingAt(effect, param, at));
  const here = $derived(time === null ? undefined : keyAt(keys, time));
  const onClip = $derived(keys.filter((k) => k.time >= 0 && k.time <= clipDuration(clip)));
  const before = $derived(onClip.findLast((k) => k.time < at && k !== here));
  const after = $derived(onClip.find((k) => k.time > at && k !== here));

  const setKey = (at: number, next: number | null, description: string, ease?: KeyframeEase) =>
    void inspector.apply(
      (t) => effectKeyOps(t, clip.id, def.type, param, at, next, ease),
      description
    );

  function change(next: number) {
    if (!keys.length) onset(def.type, { [param.key]: next });
    else if (time !== null) setKey(time, next, `Set a ${spoken} key`);
  }

  function toggle() {
    if (time === null) return;
    if (here) setKey(here.time, null, `Remove a ${spoken} key`);
    else setKey(time, value, `Add a ${spoken} key`);
  }

  const goTo = (at: number) => inspector.session.seek(clip.timelineIn + at);
</script>

<div class="flex flex-col gap-1">
  <NumberField
    label={param.label}
    range={param}
    {value}
    disabled={!!keys.length && time === null}
    onchange={change}
  />
  <div class="flex items-center gap-1">
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Previous {spoken} key"
      title="Previous key"
      disabled={!before}
      onclick={() => before && goTo(before.time)}
    >
      <Icon name="chevron-left" size={14} />
    </button>
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="{here ? 'Remove the' : 'Add a'} {spoken} key here"
      aria-pressed={!!here}
      title={here ? 'Remove the key at the playhead' : 'Add a key at the playhead'}
      disabled={time === null}
      onclick={toggle}
    >
      <Icon name="diamond" size={14} class={here ? 'fill-current text-accent' : ''} />
    </button>
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Next {spoken} key"
      title="Next key"
      disabled={!after}
      onclick={() => after && goTo(after.time)}
    >
      <Icon name="chevron-right" size={14} />
    </button>
    {#if keys.length && time === null}
      <span class="text-meta text-fg-2">Put the playhead on the clip to change it.</span>
    {/if}
  </div>
  <KeyList
    label="{name} keys"
    keys={keys.map((k) => ({
      time: k.time,
      ease: k.ease,
      text: String(Math.round(k.value * 1000) / 1000),
    }))}
    eases={EASE_PRESETS}
    onremove={(at) => setKey(at, null, `Remove a ${spoken} key`)}
    onease={(at, ease) => {
      const key = keyAt(keys, at);
      if (key) setKey(at, key.value, 'Change a curve', ease);
    }}
    onmove={time === null
      ? undefined
      : (from) =>
          void inspector.apply(
            (t) => moveEffectKeyOps(t, clip.id, def.type, param.key, from, time),
            `Move a ${spoken} key`
          )}
  />
</div>
