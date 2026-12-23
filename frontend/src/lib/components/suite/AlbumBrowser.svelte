<!-- The library's albums, then the items of the one opened. "All videos" stands beside the albums. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { plural } from '#lib/format.js';
  import { suite, thumbnailUrl } from '#lib/suite/api.js';
  import { Paged } from '#lib/suite/paged.svelte.js';
  import type { Album, Item } from '#lib/suite/types.js';
  import ItemGrid from './ItemGrid.svelte';
  import ListStatus from './ListStatus.svelte';

  let {
    library,
    picked,
    ontoggle,
    onsource,
  }: {
    library: string;
    picked: ReadonlyMap<string, Item>;
    ontoggle: (item: Item) => void;
    onsource: (title: string) => void;
  } = $props();

  const albums = new Paged<Album>();
  const items = new Paged<Item>();
  /** The opened album's title; null while the albums are listed. */
  let opened = $state<string | null>(null);

  onMount(() => void albums.load((cursor) => suite.albums(library, cursor)));

  function open(album: string | null, title: string) {
    opened = title;
    onsource(title);
    void items.load((cursor) => suite.items(library, album, cursor));
  }
</script>

<div class="flex flex-col gap-3">
  {#if opened === null}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-2">
      <li>
        <button
          type="button"
          class="surface w-full p-2 text-left"
          onclick={() => open(null, 'All videos')}
        >
          <span class="flex aspect-square items-center justify-center text-fg-3">
            <Icon name="play" size={28} />
          </span>
          <span class="block text-control">All videos</span>
        </button>
      </li>
      {#each albums.items as album (album.album_id)}
        <li>
          <button
            type="button"
            class="surface w-full p-2 text-left"
            onclick={() => open(album.album_id, album.title)}
          >
            {#if album.cover_image_id}
              <img
                src={thumbnailUrl(library, album.cover_image_id)}
                alt=""
                loading="lazy"
                class="aspect-square w-full rounded-control object-cover"
              />
            {:else}
              <span class="flex aspect-square items-center justify-center text-fg-3">
                <Icon name="library" size={28} />
              </span>
            {/if}
            <span class="mt-1 block truncate text-control">{album.title}</span>
            <span class="block text-meta text-fg-3">{plural(album.count, 'item')}</span>
          </button>
        </li>
      {/each}
    </ul>
    <ListStatus list={albums} empty="This library has no albums yet." />
  {:else}
    <div class="flex items-center gap-2">
      <button type="button" class="btn-sm" onclick={() => (opened = null)}>
        <Icon name="arrow-left" size={14} /> Albums
      </button>
      <h3 class="min-w-0 truncate text-control font-semibold">{opened}</h3>
    </div>
    <ItemGrid {library} items={items.items} {picked} {ontoggle} />
    <ListStatus list={items} empty="Nothing here." />
  {/if}
</div>
