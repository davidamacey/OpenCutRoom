<!--
  One row of the review list: what the assistant did and why, its Before and After, and the decision. Every word of it
  comes from a model, so it is shown as text only.
-->
<script lang="ts">
  import type { WorkspaceEditItem } from '@scarlet/shared';
  import DictateButton from '#lib/components/chat/DictateButton.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { formatTime } from '#lib/format.js';
  import type { Side } from '#lib/review/compare.js';
  import { actionsFor, itemKey, shownStatus, statusLabel } from '#lib/review/items.js';
  import { reviewState } from '#lib/review/review.svelte.js';

  let {
    item,
    request,
    noAssistant,
  }: {
    item: WorkspaceEditItem;
    /** The message that asked for this, where it is known. */
    request?: string;
    /** With no assistant model set up, the id of the list's note saying so: Revise is off. */
    noAssistant?: string;
  } = $props();

  const session = editorSession();
  const review = reviewState();
  const uid = $props.id();

  const actions = $derived(actionsFor(item));
  const sending = $derived(review.busy === itemKey(item));
  const locked = $derived(review.busy !== null);
  const at = $derived(item.range?.start ?? item.at);
  const shown = $derived(
    review.comparison && itemKey(review.comparison.item) === itemKey(item)
      ? review.comparison.side
      : null
  );

  // A waiting question's row is labelled with the chat's title, so it is headed by what was asked instead.
  const asked = $derived(item.itemType === 'question' && request !== undefined);

  let revising = $state(false);
  let words = $state('');
  let box = $state<HTMLTextAreaElement>();
  let dictating = $state(false);

  async function send() {
    const text = words.trim();
    if (!text) return;
    const sent = await (actions.answer ? review.answer(item, text) : review.revise(item, text));
    if (sent) {
      words = '';
      revising = false;
    }
  }

  function play(side: Side) {
    session.sourceMediaId = null;
    void review.play(item, side);
  }
</script>

<article class="surface p-3" aria-labelledby="{uid}-label" aria-busy={sending}>
  <div class="flex items-start justify-between gap-2">
    <h3 id="{uid}-label" class="min-w-0 text-body font-medium break-words">
      {asked ? request : item.label}
    </h3>
    <span class="chip {item.section === 'needs_review' ? 'chip-warn' : ''}">
      {statusLabel(shownStatus(item))}
    </span>
  </div>
  <p class="mt-1 flex flex-wrap items-center gap-2 text-meta text-fg-2">
    {#if at !== undefined}
      <button
        type="button"
        class="chip"
        aria-label="Go to {formatTime(at)}"
        onclick={() => session.seekVideo(at)}
      >
        {formatTime(at)}{item.range && item.range.end > item.range.start
          ? ` to ${formatTime(item.range.end)}`
          : ''}
      </button>
    {/if}
    {#if item.removed}
      <span>Removes {(item.removed.end - item.removed.start).toFixed(1)} s</span>
    {/if}
    {#if request !== undefined && !asked}
      <span class="min-w-0 truncate text-fg-3" title={request}>{request}</span>
    {/if}
  </p>
  {#if item.reason ?? item.summary}
    <p class="mt-1 text-meta break-words text-fg-2">{item.reason ?? item.summary}</p>
  {/if}
  {#if item.check}
    <p class="mt-1 text-meta break-words text-warn-text">Check: {item.check}</p>
  {/if}
  {#if item.todo}
    <p class="mt-1 text-meta break-words">To do: {item.todo}</p>
  {/if}

  {#if actions.answer}
    <p class="mt-2 text-body break-words">{item.question}</p>
    <div class="mt-2 flex flex-wrap gap-2">
      {#each item.questionChoices ?? [] as choice, i (i)}
        <button
          type="button"
          class="btn-sm"
          disabled={locked}
          onclick={() => review.answer(item, choice)}
        >
          {choice}
        </button>
      {/each}
    </div>
  {/if}

  {#if actions.compare || actions.keep || actions.reject || actions.revise || actions.choose || actions.unkeep}
    <div class="mt-2 flex flex-wrap items-center gap-2">
      {#if actions.compare}
        <button
          type="button"
          class="btn-sm"
          aria-pressed={shown === 'before'}
          onclick={() => play('before')}
        >
          <Icon name="play" size={14} /> Before
        </button>
        <button
          type="button"
          class="btn-sm"
          aria-pressed={shown === 'after'}
          onclick={() => play('after')}
        >
          <Icon name="play" size={14} /> After
        </button>
      {/if}
      <span class="ml-auto"></span>
      {#if actions.unkeep}
        <button
          type="button"
          class="btn-sm btn-ghost"
          disabled={locked}
          onclick={() => review.unkeep(item)}
        >
          <Icon name="undo-2" size={14} /> Undo keep
        </button>
      {/if}
      {#if actions.reject}
        <button
          type="button"
          class="btn-sm btn-ghost"
          disabled={locked}
          onclick={() => review.reject(item)}
        >
          <Icon name="x" size={14} />
          {actions.reject}
        </button>
      {/if}
      {#if actions.revise}
        <button
          type="button"
          class="btn-sm"
          aria-expanded={revising}
          aria-describedby={noAssistant}
          title={noAssistant ? 'Set up an assistant model in Settings to revise' : undefined}
          disabled={locked || !!noAssistant}
          onclick={() => (revising = !revising)}
        >
          <Icon name="pencil" size={14} /> Revise
        </button>
      {/if}
      {#if actions.keep}
        <button
          type="button"
          class="btn-sm btn-primary"
          disabled={locked}
          onclick={() => review.keep(item)}
        >
          <Icon name="check" size={14} />
          {actions.keep}
        </button>
      {/if}
      {#if actions.choose}
        <button
          type="button"
          class="btn-sm"
          disabled={locked}
          onclick={() => review.choose(item, 'keep')}
        >
          Keep footage
        </button>
        <button
          type="button"
          class="btn-sm btn-primary"
          disabled={locked}
          onclick={() => review.choose(item, 'cut')}
        >
          <Icon name="scissors" size={14} /> Cut it
        </button>
      {/if}
    </div>
  {/if}

  {#if actions.answer || (actions.revise && revising && !noAssistant)}
    <form
      class="mt-2 flex flex-col gap-2"
      onsubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      <label class="sr-only" for="{uid}-words">
        {actions.answer ? 'Your answer' : 'What should change'}
      </label>
      <textarea
        bind:this={box}
        id="{uid}-words"
        class="input"
        rows="2"
        maxlength="4000"
        placeholder={actions.answer ? 'Answer in your own words' : 'What should change?'}
        bind:value={words}></textarea>
      <div class="flex flex-wrap items-center justify-end gap-2">
        <DictateButton {box} bind:active={dictating} />
        <button
          type="submit"
          class="btn-sm btn-primary"
          disabled={locked || dictating || !words.trim()}
        >
          Send
        </button>
      </div>
    </form>
  {/if}
</article>
