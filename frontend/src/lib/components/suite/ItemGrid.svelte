<!-- Thumbnails of library items; pressing one picks it or puts it back. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatDate, formatTime } from '#lib/format.js';
  import { thumbnailUrl } from '#lib/suite/api.js';
  import type { Item } from '#lib/suite/types.js';

  let {
    library,
    items,
    picked,
    ontoggle,
  }: {
    library: string;
    items: Item[];
    picked: ReadonlyMap<string, Item>;
    ontoggle: (item: Item) => void;
  } = $props();

  function label(item: Item): string {
    const what = item.alt ?? (item.kind === 'video' ? 'Video' : 'Photo');
    const when = item.taken_local ? formatDate(item.taken_local) : '';
    return [what, when, item.moment?.why_words].filter(Boolean).join(', ');
  }
</script>

<ul class="grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-2">
  {#each items as item (item.image_id)}
    <li>
      <button
        type="button"
        class="relative block w-full overflow-hidden rounded-control border-2 bg-surface-2 {picked.has(
          item.image_id
        )
          ? 'border-accent'
          : 'border-transparent'}"
        aria-pressed={picked.has(item.image_id)}
        aria-label={label(item)}
        title={label(item)}
        onclick={() => ontoggle(item)}
      >
        <img
          src={thumbnailUrl(library, item.image_id)}
          alt=""
          loading="lazy"
          class="aspect-square w-full object-cover"
        />
        {#if picked.has(item.image_id)}
          <span class="absolute top-1 right-1 chip chip-accent">
            <Icon name="check" size={12} />
          </span>
        {/if}
        {#if item.moment}
          <span class="absolute bottom-1 left-1 chip">
            <Icon name="play" size={10} />
            {item.moment.time_words ?? formatTime(item.moment.t_s)}
          </span>
        {:else if item.kind === 'video' && item.duration_s !== null}
          <span class="absolute bottom-1 left-1 chip">{formatTime(item.duration_s)}</span>
        {/if}
      </button>
    </li>
  {/each}
</ul>
