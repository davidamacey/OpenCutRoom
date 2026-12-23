<!-- Pick from an OpenProcessor library (an album, a search or a memory) and make a project of it. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { plural } from '#lib/format.js';
  import { ApiError, errorMessage } from '#lib/api/http.js';
  import { engineError } from '#lib/engine/client.js';
  import { suite } from '#lib/suite/api.js';
  import { createFromLibrary } from '#lib/suite/create.js';
  import { pullRequest } from '#lib/suite/pick.js';
  import type { Item, Library, Memory } from '#lib/suite/types.js';
  import AlbumBrowser from './AlbumBrowser.svelte';
  import MemoryList from './MemoryList.svelte';
  import MomentSearch from './MomentSearch.svelte';

  let { oncreated }: { oncreated: (projectId: string) => void } = $props();

  const TABS = [
    { id: 'albums', label: 'Albums' },
    { id: 'search', label: 'Search' },
    { id: 'memories', label: 'Memories' },
  ];
  const idPrefix = $props.id();

  let libraries = $state<Library[] | null>(null);
  let library = $state('');
  let failure = $state<ApiError | null>(null);
  let tab = $state('albums');
  const picked = new SvelteMap<string, Item>();
  let memory = $state<Memory | null>(null);
  /** The last album or search looked at, offered as the project's name. */
  let source = $state('');
  let name = $state('');
  let creating = $state(false);
  let createError = $state<string | null>(null);

  const useMemory = $derived(tab === 'memories');
  const ready = $derived(useMemory ? memory !== null : picked.size > 0);
  const suggested = $derived((useMemory ? memory?.title : source) || 'Library edit');

  async function loadLibraries() {
    failure = null;
    try {
      libraries = (await suite.libraries()).items;
      library = libraries[0]?.id ?? '';
    } catch (error) {
      failure = error instanceof ApiError ? error : new ApiError(0, 'unknown', errorMessage(error));
    }
  }

  onMount(() => void loadLibraries());

  function choose(id: string) {
    library = id;
    picked.clear();
    memory = null;
    source = '';
  }

  function toggle(item: Item) {
    if (!picked.delete(item.image_id)) picked.set(item.image_id, item);
  }

  async function create() {
    if (!ready || creating) return;
    creating = true;
    createError = null;
    const request =
      useMemory && memory
        ? { op_project: library, memory_id: memory.memory_id }
        : pullRequest(library, [...picked.values()]);
    try {
      oncreated(await createFromLibrary(name.trim() || suggested, request));
    } catch (error) {
      createError = engineError(error);
    } finally {
      creating = false;
    }
  }
</script>

{#if failure?.code === 'op_not_configured'}
  <EmptyState title="OpenProcessor is not set up" description={failure.message} icon="library">
    {#snippet action()}
      <a class="btn" href="/settings">Open Settings</a>
    {/snippet}
  </EmptyState>
{:else if failure}
  <ErrorState message={failure.message} onretry={loadLibraries} />
{:else if libraries === null}
  <Skeleton count={3} />
{:else if libraries.length === 0}
  <EmptyState
    title="No photo library"
    description="The OpenProcessor key sees no photo library."
    icon="library"
  />
{:else}
  <div class="flex flex-col gap-3">
    {#if libraries.length > 1}
      <label class="block">
        <span class="label">Library</span>
        <select class="select" value={library} onchange={(e) => choose(e.currentTarget.value)}>
          {#each libraries as option (option.id)}
            <option value={option.id}>{option.name}</option>
          {/each}
        </select>
      </label>
    {/if}

    <Tabs
      items={TABS}
      value={tab}
      label="Where to pick from"
      {idPrefix}
      onselect={(id) => (tab = id)}
    />
    <div id="{idPrefix}-panel" role="tabpanel" aria-labelledby="{idPrefix}-tab-{tab}">
      {#key library}
        {#if tab === 'albums'}
          <AlbumBrowser {library} {picked} ontoggle={toggle} onsource={(t) => (source = t)} />
        {:else if tab === 'search'}
          <MomentSearch {library} {picked} ontoggle={toggle} onsource={(t) => (source = t)} />
        {:else}
          <MemoryList {library} chosen={memory?.memory_id ?? null} onchoose={(m) => (memory = m)} />
        {/if}
      {/key}
    </div>

    <div class="flex flex-col gap-2 border-t border-line pt-3">
      <p class="text-meta text-fg-3">
        The originals of what you pick are copied to this server. Places are passed by name, never
        as coordinates.
      </p>
      {#if createError}<ErrorState message={createError} />{/if}
      <div class="flex flex-wrap items-end gap-2">
        <label class="min-w-48 flex-1">
          <span class="label">Project name</span>
          <input class="input" placeholder={suggested} maxlength="200" bind:value={name} />
        </label>
        {#if !useMemory}
          <span class="text-meta text-fg-2" role="status">
            {plural(picked.size, 'item')} picked
          </span>
          {#if picked.size}
            <button type="button" class="btn btn-ghost" onclick={() => picked.clear()}>
              Clear
            </button>
          {/if}
        {/if}
        <button
          type="button"
          class="btn btn-primary"
          disabled={!ready || creating}
          onclick={create}
        >
          {creating ? 'Creating' : 'Create project'}
        </button>
      </div>
    </div>
  </div>
{/if}
