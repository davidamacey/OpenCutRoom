<!--
  The popover off a track header: the track's level (-inf to +24 dB, as the engine allows) and pan, and on a phone its
  switches too. A caption track has no sound, so there it is the phone's only. The popover sits in the top layer, so the
  header's scroll box does not clip it.
  https://developer.mozilla.org/en-US/docs/Web/API/Popover_API
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import type { Track } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import {
    DB_CEILING,
    DB_FLOOR,
    dbOf,
    formatDb,
    formatPan,
    gainOf,
    parseDb,
  } from '#lib/timeline/mix.js';
  import { popoverSpot } from '#lib/popover.js';
  import TrackSwitches from './TrackSwitches.svelte';

  let { track, controller }: { track: Track; controller: TimelineController } = $props();
  const id = $props.id();
  let trigger = $state<HTMLButtonElement>();
  /** The slider's value while it is dragged, saved when it is let go. */
  let draftDb = $state<number | null>(null);
  let draftPan = $state<number | null>(null);
  /** Set and not yet sent: only one edit saves at a time, and a change made meanwhile waits for it. */
  let waiting = $state<{ volume?: number; pan?: number }>({});

  const sound = $derived(track.kind !== 'caption');
  const title = $derived(`${sound ? 'Level and pan' : 'Settings'} of ${track.name}`);
  const gain = $derived(waiting.volume ?? track.volume ?? 1);
  const pan = $derived(waiting.pan ?? track.pan ?? 0);
  const shownGain = $derived(draftDb === null ? gain : gainOf(draftDb));
  const typed = $derived(formatDb(gain).replace(' dB', ''));

  function place(e: Event) {
    if (!('newState' in e) || e.newState !== 'open' || !trigger) return;
    const panel = e.currentTarget as HTMLElement;
    const { top, left } = popoverSpot(
      trigger.getBoundingClientRect(),
      panel.getBoundingClientRect(),
      {
        width: window.innerWidth,
        height: window.innerHeight,
      }
    );
    panel.style.top = `${top}px`;
    panel.style.left = `${left}px`;
  }

  function setLevel(next: number) {
    draftDb = null;
    if (next !== gain) waiting = { ...waiting, volume: next };
  }

  function setPan(next: number) {
    draftPan = null;
    if (next !== pan) waiting = { ...waiting, pan: next };
  }

  $effect(() => {
    if (controller.busy) return;
    const { volume, pan } = waiting;
    if (volume === undefined && pan === undefined) return;
    untrack(() => {
      waiting = volume === undefined ? {} : { pan };
      void controller.mixTrack(track, volume === undefined ? { pan: pan! } : { volume });
    });
  });
</script>

<button
  type="button"
  class="btn-sm btn-icon btn-ghost {sound ? '' : 'md:hidden'}"
  bind:this={trigger}
  popovertarget="{id}-mix"
  aria-label={title}
  title={sound ? `${formatDb(gain)}, pan ${formatPan(pan)}` : title}
>
  <Icon name="sliders-horizontal" />
</button>
<div
  id="{id}-mix"
  popover="auto"
  role="group"
  aria-label={title}
  class="m-0 w-64 rounded-card border border-line bg-surface-3 p-3 text-fg-1 shadow-e3"
  style:inset="auto"
  ontoggle={place}
>
  <div class="flex flex-wrap gap-2 md:hidden {sound ? 'mb-3' : ''}">
    <TrackSwitches {track} {controller} named />
  </div>
  {#if sound}
    <div class="flex flex-col gap-3">
      <label class="flex flex-col gap-1 text-meta">
        <span class="flex justify-between">
          <span>Level</span>
          <span class="text-fg-2">{formatDb(shownGain)}</span>
        </span>
        <input
          type="range"
          min={DB_FLOOR}
          max={DB_CEILING}
          step="0.5"
          value={Math.max(DB_FLOOR, dbOf(gain))}
          aria-valuetext={formatDb(shownGain)}
          oninput={(e) => (draftDb = Number(e.currentTarget.value))}
          onchange={(e) => setLevel(gainOf(Number(e.currentTarget.value)))}
        />
      </label>
      <div class="flex items-end gap-2">
        <label class="flex flex-1 flex-col gap-1 text-meta">
          <span>Level in dB</span>
          <input
            class="input"
            type="text"
            inputmode="decimal"
            value={typed}
            onchange={(e) => {
              const next = parseDb(e.currentTarget.value);
              if (next === null) e.currentTarget.value = typed;
              else setLevel(next);
            }}
          />
        </label>
        <button type="button" class="btn-sm" onclick={() => setLevel(1)}>0 dB</button>
      </div>
      <label class="flex flex-col gap-1 text-meta">
        <span class="flex justify-between">
          <span>Pan</span>
          <span class="text-fg-2">{formatPan(draftPan ?? pan)}</span>
        </span>
        <input
          type="range"
          min="-1"
          max="1"
          step="0.01"
          value={pan}
          aria-valuetext={formatPan(draftPan ?? pan)}
          oninput={(e) => (draftPan = Number(e.currentTarget.value))}
          onchange={(e) => setPan(Number(e.currentTarget.value))}
        />
      </label>
      <button type="button" class="btn-sm self-start" onclick={() => setPan(0)}>Centre</button>
    </div>
  {/if}
</div>
