<!-- What follows a paged list: loading, the error with a retry, or the button for the next page. -->
<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import type { Paged } from '#lib/suite/paged.svelte.js';

  let { list, empty }: { list: Paged<unknown>; empty: string } = $props();
</script>

{#if list.error}
  <ErrorState message={list.error.message} onretry={() => list.retry()} />
{:else if list.loading}
  <Skeleton count={3} height="h-16" />
{:else if list.cursor}
  <button type="button" class="btn self-center" onclick={() => list.more()}>Load more</button>
{:else if list.items.length === 0}
  <p class="text-body text-fg-2">{empty}</p>
{/if}
