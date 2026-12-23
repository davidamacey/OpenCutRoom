<!-- The assistant's work on this project: Needs review, Working and Done. -->
<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { groupItems, itemKey, REVIEW_TABS, type ReviewTab } from '#lib/review/items.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import ReviewCard from './ReviewCard.svelte';

  const EMPTY: Record<ReviewTab, string> = {
    needs_review: 'Nothing waits for you.',
    working: 'The assistant is not working on any edit.',
    done: 'No decided edits yet.',
  };

  const review = reviewState();
  const groups = $derived(groupItems(review.items));
  const tabs = $derived(REVIEW_TABS.map((t) => ({ ...t, count: groups[t.id].length })));
</script>

<section aria-label="Review" class="flex flex-col gap-2 p-2">
  <Tabs
    items={tabs}
    value={review.tab}
    label="Review"
    idPrefix="review"
    onselect={(id) => (review.tab = id as ReviewTab)}
  />
  <div
    id="review-panel"
    role="tabpanel"
    aria-labelledby="review-tab-{review.tab}"
    class="flex flex-col gap-2"
  >
    {#if review.error}
      <ErrorState message={review.error} onretry={() => review.refresh()} />
    {/if}
    {#each groups[review.tab] as item (itemKey(item))}
      <ReviewCard {item} />
    {:else}
      {#if review.loaded}
        <p class="py-2 text-center text-meta text-fg-3">{EMPTY[review.tab]}</p>
      {/if}
    {/each}
    {#if review.total > review.items.length}
      <p class="text-center text-meta text-fg-3">
        Showing {review.items.length} of {review.total} edits.
      </p>
    {/if}
  </div>
</section>
