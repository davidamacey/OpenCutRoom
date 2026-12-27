<!--
  The footage a video is made from, out of the library: a sentence read as chips and searched, or an album. The
  ranked picks are listed for pruning; nothing is copied here.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import ListStatus from '#lib/components/suite/ListStatus.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engineError } from '#lib/engine/client.js';
  import { plural } from '#lib/format.js';
  import { suite, thumbnailUrl } from '#lib/suite/api.js';
  import {
    readSentence,
    searchPicks,
    type Choice,
    type Pick,
    type Sentence,
  } from '#lib/suite/make.js';
  import { Paged } from '#lib/suite/paged.svelte.js';
  import type { Album, Item } from '#lib/suite/types.js';

  let {
    library,
    mode,
    words,
    results,
    picks,
    onfresh,
    onremove,
  }: {
    library: string;
    mode: 'search' | 'album';
    words: string;
    results: Paged<Item>;
    picks: Pick[];
    /** A new list is being read: what was pruned from the last one is back in play. */
    onfresh: () => void;
    onremove: (id: string) => void;
  } = $props();

  const albums = new Paged<Album>();
  let album = $state('');
  let listed = $state(false);
  let read = $state.raw<Sentence | null>(null);
  let choices: Choice[] = [];
  let asked = '';
  let reading = $state(false);
  let failure = $state<string | null>(null);

  onMount(() => {
    if (mode === 'album') void albums.load((cursor) => suite.albums(library, cursor));
  });

  async function find(sentence: string, chosen: Choice[]) {
    if (!sentence || reading) return;
    reading = true;
    failure = null;
    try {
      const understood = await readSentence(library, sentence, chosen);
      read = understood;
      asked = sentence;
      choices = chosen;
      onfresh();
      listed = true;
      await results.load((cursor) => searchPicks(library, understood, cursor));
    } catch (e) {
      failure = engineError(e);
    } finally {
      reading = false;
    }
  }

  const change = (choice: Choice) => void find(asked, [...choices, choice]);

  function show() {
    onfresh();
    listed = true;
    void results.load((cursor) => suite.items(library, album || null, cursor));
  }
</script>

<div class="flex flex-col gap-2">
  {#if mode === 'search'}
    <button
      type="button"
      class="btn self-start"
      disabled={!words.trim() || reading}
      onclick={() => find(words.trim(), [])}
    >
      <Icon name="search" size={14} /> Find picks
    </button>
    {#if read?.plain}
      <p class="text-meta text-fg-3">
        This library does not read sentences, so your words are searched as typed.
      </p>
    {:else if read?.chips.length}
      <div
        class="flex flex-wrap items-center gap-1"
        role="group"
        aria-label="What the sentence was read as"
      >
        {#each read.chips as chip (chip.chip_id)}
          {#if chip.applied}
            <button
              type="button"
              class="chip chip-accent"
              aria-label="Remove {chip.label}"
              onclick={() => change(['drop', chip.chip_id])}
            >
              {chip.label}
              <Icon name="x" size={12} />
            </button>
          {:else}
            <button type="button" class="chip" onclick={() => change(['apply', chip.chip_id])}>
              Filter by {chip.label}
            </button>
          {/if}
          {#each chip.alternatives as other (other.chip_id)}
            <button type="button" class="chip" onclick={() => change(['pick', other.chip_id])}>
              {other.label} instead
            </button>
          {/each}
        {/each}
      </div>
      {#if read.unsure}<p class="text-meta text-fg-3">
          The library is not sure of this reading.
        </p>{/if}
    {/if}
  {:else}
    <div class="flex flex-wrap items-end gap-2">
      <label class="block min-w-0">
        <span class="label">Album</span>
        <select class="select max-w-full" bind:value={album}>
          <option value="">All videos</option>
          {#each albums.items as option (option.album_id)}
            <option value={option.album_id}>{option.title} ({plural(option.count, 'item')})</option>
          {/each}
        </select>
      </label>
      <button type="button" class="btn" onclick={show}>Show picks</button>
      {#if albums.cursor}
        <button type="button" class="btn-sm btn-ghost" onclick={() => albums.more()}>
          More albums
        </button>
      {/if}
    </div>
    {#if albums.error}
      <ErrorState message={albums.error.message} onretry={() => albums.retry()} />
    {/if}
  {/if}
  {#if failure}<ErrorState message={failure} />{/if}

  {#if picks.length}
    <p class="text-meta text-fg-2" role="status">{plural(picks.length, 'pick')}</p>
    <ul
      class="grid max-h-80 grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-2 overflow-y-auto"
      aria-label="Picks"
    >
      {#each picks as pick, i (pick.image_id)}
        <li class="relative">
          <img
            src={thumbnailUrl(library, pick.image_id)}
            alt={pick.label}
            loading="lazy"
            class="aspect-square w-full rounded-control bg-surface-2 object-cover"
          />
          <button
            type="button"
            class="btn-sm btn-icon absolute top-1 right-1"
            aria-label="Remove pick {i + 1}: {pick.label}"
            onclick={() => onremove(pick.image_id)}
          >
            <Icon name="x" size={12} />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if listed}<ListStatus list={results} empty="Nothing matched." />{/if}
</div>
