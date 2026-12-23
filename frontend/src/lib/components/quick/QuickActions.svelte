<!--
  One-click edits: each button sends the assistant a request with the right skill, the chosen options and where the
  editor is, and the runs they started are followed below. The requests are ordinary chats.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { Change } from '@scarlet/timeline';
  import { agentChoices, runChoiceOf, selectChoice } from '#lib/chat/agentChoices.js';
  import { chatThreads } from '#lib/chat/chatState.js';
  import { ChatStore } from '#lib/chat/chatStore.svelte.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engineError } from '#lib/engine/client.js';
  import { formatTime } from '#lib/format.js';
  import {
    blockedReason,
    instructionFor,
    QUICK_ACTIONS,
    type QuickAction,
    type QuickContext,
    type Values,
  } from '#lib/quick/actions.js';
  import { mixTasks, quickRuns, runState } from '#lib/quick/runs.js';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import ActionCard from './ActionCard.svelte';
  import RunCard from './RunCard.svelte';

  /** Runs listed under the buttons; older ones stay in the chat. */
  const RUNS_SHOWN = 5;

  const session = editorSession();
  const store = new ChatStore(session.projectId);

  let values = $state<Record<string, Values>>({});
  /** The action whose request is going out. */
  let sending = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const choices = $derived(agentChoices(store.hosts));
  const picked = $derived(selectChoice(choices, session.project?.chatModel));
  const model = $derived(
    picked.choice && runChoiceOf(picked.choice, session.project?.chatModel?.effort)
  );
  const context = $derived<QuickContext>({
    range: session.range,
    clipIds: session.selectedClipIds,
    media: session.project?.media ?? [],
  });
  const runs = $derived(quickRuns(chatThreads(store.data, session.project?.branch), RUNS_SHOWN));
  const atWork = $derived(
    new Set(runs.filter((r) => runState(r.thread).busy).map((r) => r.action.id))
  );

  onMount(() => {
    const stop = store.start();
    void store.load();
    return stop;
  });

  async function act(action: () => Promise<unknown>) {
    busy = true;
    error = null;
    try {
      await action();
    } catch (e) {
      error = engineError(e);
    } finally {
      busy = false;
    }
  }

  async function run(action: QuickAction) {
    if (!model) return;
    sending = action.id;
    const place = {
      version: session.timeline?.version,
      playhead: session.playhead,
      range: session.range,
      clipIds: session.selectedClipIds,
    };
    const text = instructionFor(action, values[action.id] ?? {}, context);
    await act(() => store.send(text, model, place, undefined));
    sending = null;
  }

  function show(change: Change) {
    session.seek(change.ranges[0].start);
  }
</script>

<section aria-label="Quick edits" class="flex h-full min-h-0 flex-col gap-2 overflow-y-auto p-2">
  <header class="flex flex-wrap items-center gap-2">
    <h2 class="min-w-0 flex-1 text-control font-semibold">Quick edits</h2>
    {#if session.range}
      <button
        type="button"
        class="chip chip-accent"
        aria-label="Remove the marked range"
        onclick={() => (session.range = null)}
      >
        Range {formatTime(session.range.start)} to {formatTime(session.range.end)}
        <Icon name="x" size={12} />
      </button>
    {:else if session.selectedClipIds.length}
      <button
        type="button"
        class="chip chip-accent"
        aria-label="Clear the clip selection"
        onclick={() => (session.selectedClipIds = [])}
      >
        {session.selectedClipIds.length} selected
        <Icon name="x" size={12} />
      </button>
    {:else}
      <span class="chip">Whole edit</span>
    {/if}
  </header>

  {#if store.error}
    <ErrorState message={store.error} onretry={() => void store.load()} />
  {/if}
  {#if store.hostsError}
    <p class="text-meta text-danger-text" role="alert">{store.hostsError}</p>
  {:else if picked.unavailable}
    <p class="text-meta text-warn-text">
      This project’s model is unavailable. Choose another one in the chat.
    </p>
  {:else if !store.loading && !choices.length}
    <p class="text-meta text-fg-2">
      No assistant is connected. <a class="underline" href="/settings">Set one up in Settings</a>.
    </p>
  {/if}
  {#if error}<p class="text-meta text-danger-text" role="alert">{error}</p>{/if}

  <ul class="flex flex-col gap-2">
    {#each QUICK_ACTIONS as action (action.id)}
      <ActionCard
        {action}
        options={action.options(context)}
        values={values[action.id] ?? {}}
        blocked={blockedReason(action, context)}
        state={sending === action.id ? 'sending' : atWork.has(action.id) ? 'running' : 'idle'}
        disabled={!model || busy}
        onchange={(key, value) => (values[action.id] = { ...values[action.id], [key]: value })}
        onrun={() => void run(action)}
      />
    {/each}
  </ul>

  {#if runs.length}
    <h2 class="text-control font-semibold">Runs</h2>
    {#each runs as { action, thread }, i (thread.id)}
      <RunCard
        label={action.label}
        {thread}
        open={i === 0}
        projectId={session.projectId}
        events={store.data.events}
        mixes={mixTasks(thread, store.data.tasks)}
        {busy}
        onanswer={(task, text) => void act(() => store.answer(task, text))}
        oncancel={(task) => void act(() => store.cancel(task))}
        onretry={(task) => void act(() => store.retry(task, model))}
        onshow={show}
      />
    {/each}
  {/if}
</section>
