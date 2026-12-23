<!-- The keyframes of one property: when each is, what it holds, and a way to take it off. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatTimestamp } from '#lib/format.js';
  import { readableName } from '#lib/inspector/labels.js';

  let {
    keys,
    label,
    onremove,
    eases,
    onease,
    onmove,
  }: {
    keys: { time: number; text: string; ease?: unknown }[];
    label: string;
    onremove: (time: number) => void;
    /** Given with `onease`, each key's curve can be chosen. */
    eases?: readonly string[];
    onease?: (time: number, ease: string) => void;
    /** Given while the playhead is over the clip: take a key there. */
    onmove?: (time: number) => void;
  } = $props();
</script>

{#if keys.length}
  <ul class="flex flex-col gap-1" aria-label={label}>
    {#each keys as key (key.time)}
      <li class="flex flex-wrap items-center gap-x-2 gap-y-1 text-meta tabular-nums">
        <span class="w-16 shrink-0 text-fg-2">{formatTimestamp(key.time)}</span>
        <span class="min-w-12 flex-1 truncate">{key.text}</span>
        {#if eases && onease && typeof key.ease === 'string'}
          <select
            class="select w-36 shrink-0"
            aria-label="Curve after {formatTimestamp(key.time)}"
            value={key.ease}
            onchange={(e) => onease(key.time, e.currentTarget.value)}
          >
            {#each eases as ease (ease)}<option value={ease}>{readableName(ease)}</option>{/each}
          </select>
        {/if}
        {#if onmove}
          <button
            type="button"
            class="btn-sm btn-ghost btn-icon"
            aria-label="Move the key at {formatTimestamp(key.time)} to the playhead"
            title="Move to the playhead"
            onclick={() => onmove(key.time)}
          >
            <Icon name="crosshair" size={14} />
          </button>
        {/if}
        <button
          type="button"
          class="btn-sm btn-ghost btn-icon"
          aria-label="Remove the key at {formatTimestamp(key.time)}"
          onclick={() => onremove(key.time)}
        >
          <Icon name="x" size={14} />
        </button>
      </li>
    {/each}
  </ul>
{/if}
