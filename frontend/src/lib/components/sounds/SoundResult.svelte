<!-- One result of a search for free sounds: who made it, its licence and credit line, a player, and the ways to add it. -->
<script lang="ts">
  import { previewUrl, type LibrarySound } from '#lib/api/sounds.js';
  import { clock } from '#lib/voice/voices.js';
  import Icon from '../ui/Icon.svelte';

  let {
    item,
    busy,
    at,
    onadd,
    onplace,
  }: {
    item: LibrarySound;
    busy: boolean;
    /** The playhead, as shown. */
    at: string;
    onadd: () => void;
    onplace: () => void;
  } = $props();

  const about = $derived(
    [
      item.creator && `by ${item.creator}`,
      item.seconds && clock(item.seconds),
      item.bpm && `${Math.round(item.bpm)} BPM`,
    ].filter(Boolean)
  );

  /** One sound at a time. */
  function onplay(e: Event) {
    const mine = e.currentTarget as HTMLAudioElement;
    for (const other of mine.closest('ul')?.querySelectorAll('audio') ?? [])
      if (other !== mine) other.pause();
  }
</script>

<li class="flex flex-col gap-2 rounded-card border border-line p-3">
  <div class="flex flex-wrap items-baseline gap-x-2">
    <h3 class="min-w-0 text-body font-semibold break-words">{item.title}</h3>
    <span class="text-meta text-fg-2">{about.join(' · ')}</span>
  </div>
  <p class="flex flex-wrap gap-x-3 text-meta text-fg-2">
    {#if item.licence.url}
      <a class="underline" href={item.licence.url} target="_blank" rel="noopener noreferrer">
        {item.licence.id}
      </a>
    {:else}
      <span>{item.licence.id}</span>
    {/if}
    {#if item.licence.home_use_only}<span>For home use only</span>{/if}
    {#if item.page_url}
      <a class="underline" href={item.page_url} target="_blank" rel="noopener noreferrer">
        Page of the sound
      </a>
    {/if}
  </p>
  <p class="text-meta break-words text-fg-2">
    {#if item.unusable}
      Cannot be added. {item.unusable}
    {:else if item.credit}
      Credit: {item.credit}
    {:else}
      No credit needed.
    {/if}
  </p>
  {#if item.preview_url}
    <audio
      class="w-full"
      controls
      preload="none"
      src={previewUrl(item.preview_url)}
      aria-label="Preview of {item.title}"
      {onplay}
    ></audio>
  {/if}
  {#if !item.unusable}
    <div class="flex flex-wrap justify-end gap-2">
      <button type="button" class="btn-sm" disabled={busy} onclick={onadd}>
        <Icon name="plus" size={14} /> Add to media
      </button>
      <button type="button" class="btn-sm" disabled={busy} onclick={onplace}>
        <Icon name="audio-lines" size={14} /> Add at {at}
      </button>
    </div>
  {/if}
</li>
