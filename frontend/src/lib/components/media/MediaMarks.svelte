<!-- The editor's rating and keywords of one file, and what the library or a measurement says of it. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import type { Marks, MediaFactsItem } from '#lib/api/generated/types.gen.js';
  import { formatDate } from '#lib/format.js';

  let { facts, onmark }: { facts: MediaFactsItem; onmark: (marks: Marks) => void } = $props();

  let rating = $state(untrack(() => facts.rating));
  let keywords = $state(untrack(() => facts.keywords.join(', ')));

  const known = $derived(
    [
      ['Caption', facts.caption],
      ['People', facts.people.map((p) => p.name).join(', ')],
      ['Place', facts.place],
      ['Taken', facts.taken_local ? formatDate(facts.taken_local) : null],
      ['In view', facts.objects.join(', ')],
      ['Said', facts.speech],
      ['Note', facts.analysis.note],
    ].filter(([, value]) => value)
  );

  function save(event: SubmitEvent) {
    event.preventDefault();
    onmark({
      rating: Number(rating),
      keywords: keywords
        .split(',')
        .map((k) => k.trim())
        .filter(Boolean),
    });
  }
</script>

<form class="flex flex-wrap items-end gap-2" onsubmit={save}>
  <label>
    <span class="label">Rating</span>
    <select
      class="select"
      name="rating"
      value={String(rating)}
      onchange={(e) => (rating = Number(e.currentTarget.value))}
    >
      <option value="0">Not rated</option>
      {#each [1, 2, 3, 4, 5] as stars (stars)}
        <option value={String(stars)}>{stars} of 5</option>
      {/each}
    </select>
  </label>
  <label class="min-w-40 flex-1">
    <span class="label">Keywords, separated by commas</span>
    <input class="input" name="keywords" bind:value={keywords} />
  </label>
  <button type="submit" class="btn">Save</button>
</form>
{#if known.length}
  <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-meta">
    {#each known as [term, value] (term)}
      <dt class="text-fg-3">{term}</dt>
      <dd class="min-w-0 break-words">{value}</dd>
    {/each}
  </dl>
{/if}
