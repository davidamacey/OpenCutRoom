<!--
  The takes of one clip: see each, propose one for the cut (a change to review) or ask for another. For the editor page;
  it reads the session and the review from context.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { findClipLocation } from '@scarlet/timeline';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import { ClipTakes } from '#lib/takes/takes.svelte.js';

  let { clipId }: { clipId: string } = $props();

  const session = editorSession();
  const review = reviewState();
  const openReview = () => void (session.panel = 'review');
  const shown = $derived.by(() => {
    const clip = session.timeline && findClipLocation(session.timeline, clipId)?.clip;
    return clip?.kind === 'media' ? clip.mediaId : null;
  });
  const takes = $derived(new ClipTakes(session.projectId, clipId, review, () => shown, openReview));
  const generateHref = $derived(
    `/p/${encodeURIComponent(session.projectId)}/generate?clip=${encodeURIComponent(clipId)}&t=${session.playhead}`
  );

  $effect(() => {
    const current = takes;
    return untrack(() => current.start());
  });
</script>

<section aria-label="Takes" class="flex flex-col gap-2 p-2">
  <div class="flex items-center justify-between gap-2">
    <h2 class="text-body font-semibold">Takes</h2>
    <a href={generateHref} class="btn-sm"><Icon name="plus" size={14} /> New take</a>
  </div>
  {#if takes.error}
    <ErrorState message={takes.error} onretry={() => takes.refresh()} />
  {:else if takes.items.length === 0}
    <p class="text-meta text-fg-2">This clip has no generated takes.</p>
  {/if}
  <ul class="flex flex-col gap-1">
    {#each takes.items as take (take.id)}
      <li
        class="flex items-center gap-2 rounded-control border p-1 {takes.inUse(take)
          ? 'border-accent-line bg-accent-soft'
          : 'border-transparent'}"
      >
        <img
          src={engine.frameUrl(take.media_id, 0, 160)}
          alt=""
          loading="lazy"
          class="h-12 w-20 shrink-0 rounded-chip bg-black object-contain"
        />
        <div class="min-w-0 flex-1">
          <p class="truncate text-control" title={take.prompt}>
            {take.provider === 'original' ? 'Original' : take.prompt}
          </p>
          {#if take.model}<p class="truncate text-meta text-fg-3">{take.model}</p>{/if}
        </div>
        {#if takes.inUse(take)}
          <span class="chip chip-success"><Icon name="check" size={12} /> In use</span>
        {:else if takes.waits(take.id)}
          <button type="button" class="btn-sm" onclick={openReview}>Waits in Review</button>
        {:else}
          <button
            type="button"
            class="btn-sm"
            disabled={takes.busy !== null}
            onclick={() => takes.use(take.id)}
          >
            Use
          </button>
        {/if}
      </li>
    {/each}
  </ul>
  {#if takes.nextCursor}
    <button type="button" class="btn-sm self-start" onclick={() => takes.more()}>
      Older takes
    </button>
  {/if}
</section>
