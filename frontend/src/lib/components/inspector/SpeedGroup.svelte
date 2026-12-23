<!--
  Speed, reverse, freeze and speed ramps. Linked sound that is selected too changes with the clip, and later clips on
  those tracks move to fit.
-->
<script lang="ts">
  import { speedAt } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import {
    flatSpeed,
    frozen,
    rampKey,
    retimeOps,
    reversed,
    type Retime,
  } from '#lib/inspector/speed.js';
  import { selectedGroup } from '#lib/timeline/linked.js';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed } = $props();

  const clip = $derived(placed.clip);
  const time = $derived(inspector.localTime(clip.id));

  const retime = (change: Retime, description: string) =>
    void inspector.apply(
      (t) => retimeOps(t, selectedGroup(clip.id, t, inspector.session.selectedClipIds), change),
      description
    );
</script>

<Group title="Speed">
  <NumberField
    label="Speed (times)"
    range={RANGES.speed}
    slider={false}
    value={clip.speed}
    onchange={(v) => retime(flatSpeed(v), 'Set speed')}
  />
  <div class="flex flex-wrap gap-x-4">
    <Toggle
      label="Play backwards"
      checked={!!clip.reverse}
      onchange={(on) => retime(reversed(on), on ? 'Reverse' : 'Play forwards')}
    />
    <Toggle
      label="Hold the first frame"
      checked={!!clip.freezeFrame}
      onchange={(on) => retime(frozen(on), on ? 'Freeze frame' : 'Unfreeze')}
    />
  </div>
  {#if time !== null}
    <NumberField
      label="Ramp: speed at the playhead"
      range={RANGES.speed}
      slider={false}
      value={speedAt(clip, time)}
      onchange={(v) => retime(rampKey(time, v), 'Ramp the speed')}
    />
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() => retime(rampKey(time, speedAt(clip, time) || 1), 'Add a speed key')}
    >
      Add a speed key here
    </button>
  {/if}
  <KeyList
    label="Speed keys"
    keys={(clip.speedKeyframes ?? []).map((k) => ({ time: k.time, text: `${k.speed} times` }))}
    onremove={(at) => retime(rampKey(at, null), 'Remove a speed key')}
  />
  <p class="text-meta text-fg-2">Later clips on the same tracks move to fit the new length.</p>
</Group>
