<!-- The assistant's work on this project: Needs review, Working and Done. Edits made by hand are not listed. -->
<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { agentChoices } from '#lib/chat/agentChoices.js';
  import { chatStore } from '#lib/editor/shared.js';
  import {
    actionsFor,
    groupItems,
    itemKey,
    requestOf,
    REVIEW_TABS,
    type ReviewTab,
  } from '#lib/review/items.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import { isHandEdit } from '#lib/timeline/handEdit.js';
  import ReviewCard from './ReviewCard.svelte';

  const EMPTY: Record<ReviewTab, string> = {
    needs_review: 'Nothing waits for you.',
    working: 'The assistant is not working on any edit.',
    done: 'No decided edits yet.',
  };

  const uid = $props.id();
  const review = reviewState();
  // The chat's store holds every change record and task: who made each row's change, and what was asked.
  const chat = chatStore();
  const hand = $derived(new Set(chat.data.changes.filter(isHandEdit).map((change) => change.id)));
  const listed = $derived(review.items.filter((i) => !i.changeId || !hand.has(i.changeId)));
  const hidden = $derived(review.items.length - listed.length);
  const groups = $derived(groupItems(chat.loading ? [] : listed));
  const tabs = $derived(REVIEW_TABS.map((t) => ({ ...t, count: groups[t.id].length })));
  // With no model set up there is nobody to send a revision to.
  const noAssistant = $derived(chat.hostsLoaded && !agentChoices(chat.hosts).length);
  const unrevisable = $derived(noAssistant && groups[review.tab].some((i) => actionsFor(i).revise));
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
    {#if unrevisable}
      <p id="{uid}-no-assistant" class="text-meta text-fg-2">
        Revise needs an assistant model. <a class="underline" href="/settings">
          Set one up in Settings
        </a>.
      </p>
    {/if}
    {#each groups[review.tab] as item (itemKey(item))}
      <ReviewCard
        {item}
        request={requestOf(item, chat.data)}
        noAssistant={noAssistant ? `${uid}-no-assistant` : undefined}
      />
    {:else}
      {#if review.loaded && !chat.loading}
        <p class="py-2 text-center text-meta text-fg-3">{EMPTY[review.tab]}</p>
      {/if}
    {/each}
    {#if review.total > review.items.length}
      <p class="text-center text-meta text-fg-3">
        Showing {listed.length} of {review.total - hidden} edits.
      </p>
    {/if}
  </div>
</section>
