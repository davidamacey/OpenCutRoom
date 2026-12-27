<!-- Search, filters and order of the bin. They narrow one another. -->
<script lang="ts">
  import type { MediaSort, MediaView } from '#lib/media/view.js';

  let {
    view,
    keywords,
    onchange,
  }: {
    view: MediaView;
    keywords: string[];
    onchange: (change: Partial<MediaView>) => void;
  } = $props();
</script>

<input
  type="search"
  class="input"
  aria-label="Search media"
  placeholder="Search"
  value={view.search}
  oninput={(e) => onchange({ search: e.currentTarget.value })}
/>
<div class="grid grid-cols-2 gap-1">
  <select
    class="select"
    aria-label="Kind"
    value={view.kind}
    onchange={(e) => onchange({ kind: e.currentTarget.value as MediaView['kind'] })}
  >
    <option value="">Every kind</option>
    <option value="video">Video</option>
    <option value="audio">Sound</option>
    <option value="image">Pictures</option>
  </select>
  <select
    class="select"
    aria-label="Sort by"
    value={view.sort}
    onchange={(e) => onchange({ sort: e.currentTarget.value as MediaSort })}
  >
    <option value="added">Order added</option>
    <option value="name">Name</option>
    <option value="taken">Date taken</option>
    <option value="duration">Longest first</option>
    <option value="rating">Best rated</option>
  </select>
  <select
    class="select"
    aria-label="Rating"
    value={String(view.minRating)}
    onchange={(e) => onchange({ minRating: Number(e.currentTarget.value) })}
  >
    <option value="0">Any rating</option>
    {#each [1, 2, 3, 4, 5] as stars (stars)}
      <option value={String(stars)}>{stars} or more</option>
    {/each}
  </select>
  <select
    class="select"
    aria-label="Keyword"
    value={view.keyword}
    disabled={!keywords.length}
    onchange={(e) => onchange({ keyword: e.currentTarget.value })}
  >
    <option value="">Any keyword</option>
    {#each keywords as keyword (keyword)}
      <option value={keyword}>{keyword}</option>
    {/each}
  </select>
</div>
