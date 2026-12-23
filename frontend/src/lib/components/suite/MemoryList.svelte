<!-- The library's memories. A chosen memory brings its own shots, so its edit becomes the first timeline. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { plural } from '#lib/format.js';
  import { suite, thumbnailUrl } from '#lib/suite/api.js';
  import { Paged } from '#lib/suite/paged.svelte.js';
  import type { Memory } from '#lib/suite/types.js';
  import ListStatus from './ListStatus.svelte';

  let {
    library,
    chosen,
    onchoose,
  }: {
    library: string;
    chosen: string | null;
    onchoose: (memory: Memory | null) => void;
  } = $props();

  const memories = new Paged<Memory>();

  onMount(() => void memories.load((cursor) => suite.memories(library, cursor)));
</script>

<div class="flex flex-col gap-3">
  <ul class="flex flex-col gap-1">
    {#each memories.items as memory (memory.memory_id)}
      <li>
        <button
          type="button"
          class="flex w-full items-center gap-3 rounded-control border p-2 text-left {chosen ===
          memory.memory_id
            ? 'border-accent-line bg-accent-soft'
            : 'border-line'}"
          aria-pressed={chosen === memory.memory_id}
          onclick={() => onchoose(chosen === memory.memory_id ? null : memory)}
        >
          {#if memory.cover_image_id}
            <img
              src={thumbnailUrl(library, memory.cover_image_id)}
              alt=""
              loading="lazy"
              class="size-12 rounded-control object-cover"
            />
          {/if}
          <span class="min-w-0 flex-1">
            <span class="block truncate text-control">{memory.title}</span>
            <span class="block truncate text-meta text-fg-3">
              {[memory.subtitle, plural(memory.photo_count, 'photo')].filter(Boolean).join(', ')}
            </span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
  <ListStatus list={memories} empty="This library has no memories yet." />
</div>
