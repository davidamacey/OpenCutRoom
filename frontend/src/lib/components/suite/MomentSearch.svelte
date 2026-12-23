<!-- Search the library by words and named people; a video that matches carries the moment. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { suite } from '#lib/suite/api.js';
  import { Paged } from '#lib/suite/paged.svelte.js';
  import type { Item, Person } from '#lib/suite/types.js';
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

  const people = new Paged<Person>();
  const results = new Paged<Item>();
  const persons = new SvelteSet<string>();
  let words = $state('');
  let searched = $state(false);
  const inputId = $props.id();

  onMount(() => void people.load((cursor) => suite.people(library, cursor)));

  function search(event: SubmitEvent) {
    event.preventDefault();
    const q = words.trim();
    const ids = [...persons];
    if (!q && ids.length === 0) return;
    searched = true;
    if (q) onsource(q);
    void results.load((cursor) => suite.moments(library, q, ids, cursor));
  }

  function toggle(person: string) {
    if (!persons.delete(person)) persons.add(person);
  }
</script>

<div class="flex flex-col gap-3">
  <form class="flex gap-2" onsubmit={search}>
    <label class="sr-only" for={inputId}>What to look for</label>
    <input
      id={inputId}
      class="input"
      placeholder="blowing out candles"
      maxlength="500"
      bind:value={words}
    />
    <button type="submit" class="btn" disabled={!words.trim() && persons.size === 0}>
      <Icon name="search" size={14} /> Search
    </button>
  </form>

  {#if people.items.length}
    <div class="flex flex-wrap items-center gap-1" role="group" aria-label="People in the picture">
      <Icon name="users" size={14} class="text-fg-3" />
      {#each people.items as person (person.person_id)}
        <button
          type="button"
          class="chip {persons.has(person.person_id) ? 'chip-accent' : ''}"
          aria-pressed={persons.has(person.person_id)}
          onclick={() => toggle(person.person_id)}
        >
          {person.name}
        </button>
      {/each}
      {#if people.cursor}
        <button type="button" class="btn-sm btn-ghost" onclick={() => people.more()}>
          More people
        </button>
      {/if}
    </div>
    <p class="text-meta text-fg-3">
      Only people named in the library are listed. A name may have been matched to a face
      automatically.
    </p>
  {:else if people.error}
    <p class="text-meta text-fg-3">People are not available: {people.error.message}</p>
  {/if}

  {#if searched}
    <ItemGrid {library} items={results.items} {picked} {ontoggle} />
    <ListStatus list={results} empty="Nothing matched." />
  {/if}
</div>
