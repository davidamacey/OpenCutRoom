<!-- The keyframes of one property: when each is, what it holds, its curve, and a way to take it off. -->
<script lang="ts">
  import type { KeyframeEase } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatTimestamp } from '#lib/format.js';
  import { bezierFrom } from '#lib/inspector/keys.js';
  import { readableName } from '#lib/inspector/labels.js';
  import CurveEditor from './CurveEditor.svelte';

  let {
    keys,
    label,
    onremove,
    eases,
    onease,
    onmove,
  }: {
    keys: { time: number; text: string; ease?: KeyframeEase }[];
    label: string;
    onremove: (time: number) => void;
    /** Given with `onease`, each key's curve can be chosen. */
    eases?: readonly string[];
    onease?: (time: number, ease: KeyframeEase) => void;
    /** Given while the playhead is over the clip: take a key there. */
    onmove?: (time: number) => void;
  } = $props();

  /** The key whose curve is open. */
  let shaping = $state<number>();

  /** A trim leaves keys before the clip's start; they still shape it. */
  const when = (time: number) => (time < 0 ? `-${formatTimestamp(-time)}` : formatTimestamp(time));

  function choose(key: { time: number; ease?: KeyframeEase }, value: string) {
    if (value !== 'custom') return onease?.(key.time, value as KeyframeEase);
    shaping = key.time;
    onease?.(key.time, bezierFrom(key.ease!));
  }
</script>

{#if keys.length}
  <ul class="flex flex-col gap-1" aria-label={label}>
    {#each keys as key (key.time)}
      <li class="flex flex-wrap items-center gap-x-2 gap-y-1 text-meta tabular-nums">
        <span class="w-16 shrink-0 text-fg-2">{when(key.time)}</span>
        <span class="min-w-12 flex-1 truncate">{key.text}</span>
        {#if eases && onease && key.ease !== undefined}
          <select
            class="select w-36 shrink-0"
            aria-label="Curve after {when(key.time)}"
            value={Array.isArray(key.ease) ? 'custom' : key.ease}
            onchange={(e) => choose(key, e.currentTarget.value)}
          >
            {#each eases as ease (ease)}<option value={ease}>{readableName(ease)}</option>{/each}
            <option value="custom">Custom (bezier)</option>
          </select>
          <button
            type="button"
            class="btn-sm btn-ghost btn-icon"
            aria-label="Shape the curve after {when(key.time)}"
            title="Show the curve"
            aria-expanded={shaping === key.time}
            onclick={() => (shaping = shaping === key.time ? undefined : key.time)}
          >
            <Icon name="spline" size={14} />
          </button>
        {/if}
        {#if onmove}
          <button
            type="button"
            class="btn-sm btn-ghost btn-icon"
            aria-label="Move the key at {when(key.time)} to the playhead"
            title="Move to the playhead"
            onclick={() => onmove(key.time)}
          >
            <Icon name="crosshair" size={14} />
          </button>
        {/if}
        <button
          type="button"
          class="btn-sm btn-ghost btn-icon"
          aria-label="Remove the key at {when(key.time)}"
          onclick={() => onremove(key.time)}
        >
          <Icon name="x" size={14} />
        </button>
        {#if shaping === key.time && onease && key.ease !== undefined}
          <CurveEditor ease={key.ease} onchange={(ease) => onease(key.time, ease)} />
        {/if}
      </li>
    {/each}
  </ul>
{/if}
