<!--
  Speed, reverse, freeze and speed ramps. Speed, reverse and freeze change every clip selected, a ramp the clip edited
  and its selected linked sound; later clips on those tracks move to fit.
-->
<script lang="ts">
  import { speedAt, type Timeline } from '@scarlet/timeline';
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import type { Placed } from '#lib/inspector/targets.js';
  import {
    flatSpeed,
    frozen,
    rampKey,
    retimeIds,
    retimeOps,
    reversed,
    type Retime,
  } from '#lib/inspector/speed.js';
  import { selectedGroup } from '#lib/timeline/linked.js';
  import Group from './Group.svelte';
  import KeyList from './KeyList.svelte';
  import NumberField from './NumberField.svelte';
  import SmoothMotion from './SmoothMotion.svelte';
  import Toggle from './Toggle.svelte';

  let { inspector, placed }: { inspector: Inspector; placed: Placed } = $props();

  const clip = $derived(placed.clip);
  /** A video that plays slower than its file somewhere, so it lacks pictures there. */
  const slowed = $derived(
    !inspector.noTools(clip) &&
      !clip.freezeFrame &&
      placed.track.kind === 'video' &&
      inspector.timeline.media.get(clip.mediaId)?.kind === 'video' &&
      (clip.speedKeyframes?.length ? clip.speedKeyframes.some((k) => k.speed < 1) : clip.speed < 1)
  );

  const time = $derived(inspector.localTime(clip.id));

  /** Speed, reverse and freeze change every clip selected; a ramp's keys are times within the clip edited. */
  const all = (t: Timeline, selected: readonly string[]) =>
    retimeIds(t, clip.id, selected, inspector.timeline.media);

  const retime = (change: Retime, description: string, ids = all) =>
    void inspector.apply(
      (t) => retimeOps(t, ids(t, inspector.session.selectedClipIds), change),
      description
    );
  const ramp = (change: Retime, description: string) =>
    retime(change, description, (t, selected) => selectedGroup(clip.id, t, selected));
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
      onchange={(v) => ramp(rampKey(time, v), 'Ramp the speed')}
    />
    <button
      type="button"
      class="btn-sm self-start"
      onclick={() => ramp(rampKey(time, speedAt(clip, time) || 1), 'Add a speed key')}
    >
      Add a speed key here
    </button>
  {/if}
  <KeyList
    label="Speed keys"
    keys={(clip.speedKeyframes ?? []).map((k) => ({ time: k.time, text: `${k.speed} times` }))}
    onremove={(at) => ramp(rampKey(at, null), 'Remove a speed key')}
  />
  {#if slowed}
    <SmoothMotion clipId={clip.id} session={inspector.session} />
  {/if}
  <p class="text-meta text-fg-2">
    {#if inspector.selected.length > 1}
      Speed, reverse and freeze change all the clips selected; ramps change the clip edited.
    {/if}
    Later clips on the same tracks move to fit the new length.
  </p>
</Group>
