<!-- Pick from an OpenProcessor library: an album, a search or a memory. The footer shows once there is a library. -->
<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { ApiError, errorMessage } from '#lib/api/http.js';
  import { suite } from '#lib/suite/api.js';
  import type { LibrarySelection } from '#lib/suite/selection.svelte.js';
  import type { Library } from '#lib/suite/types.js';
  import AlbumBrowser from './AlbumBrowser.svelte';
  import MemoryList from './MemoryList.svelte';
  import MomentSearch from './MomentSearch.svelte';

  let { selection, footer }: { selection: LibrarySelection; footer: Snippet } = $props();

  const TABS = [
    { id: 'albums', label: 'Albums' },
    { id: 'search', label: 'Search' },
    { id: 'memories', label: 'Memories' },
  ];
  const idPrefix = $props.id();

  let libraries = $state<Library[] | null>(null);
  let failure = $state<ApiError | null>(null);

  async function loadLibraries() {
    failure = null;
    try {
      libraries = (await suite.libraries()).items;
      selection.choose(libraries[0]?.id ?? '');
    } catch (error) {
      failure = error instanceof ApiError ? error : new ApiError(0, 'unknown', errorMessage(error));
    }
  }

  onMount(() => void loadLibraries());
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
        <select
          class="select"
          value={selection.library}
          onchange={(e) => selection.choose(e.currentTarget.value)}
        >
          {#each libraries as option (option.id)}
            <option value={option.id}>{option.name}</option>
          {/each}
        </select>
      </label>
    {/if}

    <Tabs
      items={TABS}
      value={selection.tab}
      label="Where to pick from"
      {idPrefix}
      onselect={(id) => (selection.tab = id)}
    />
    <div id="{idPrefix}-panel" role="tabpanel" aria-labelledby="{idPrefix}-tab-{selection.tab}">
      {#key selection.library}
        {#if selection.tab === 'albums'}
          <AlbumBrowser
            library={selection.library}
            picked={selection.picked}
            ontoggle={(item) => selection.toggle(item)}
            onsource={(t) => (selection.source = t)}
          />
        {:else if selection.tab === 'search'}
          <MomentSearch
            library={selection.library}
            picked={selection.picked}
            ontoggle={(item) => selection.toggle(item)}
            onsource={(t) => (selection.source = t)}
          />
        {:else}
          <MemoryList
            library={selection.library}
            chosen={selection.memory?.memory_id ?? null}
            onchoose={(m) => (selection.memory = m)}
          />
        {/if}
      {/key}
    </div>

    <div class="flex flex-col gap-2 border-t border-line pt-3">
      <p class="text-meta text-fg-3">
        The originals of what you pick are copied to this server. Places are passed by name, never
        as coordinates.
      </p>
      {@render footer()}
    </div>
  </div>
{/if}
