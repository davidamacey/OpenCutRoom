<!-- The assistant: conversations about this project, and the message box that starts or continues one. -->
<script lang="ts">
  import { tick } from 'svelte';
  import type { Task } from '@scarlet/shared';
  import type { Change } from '@scarlet/timeline';
  import {
    agentChoices,
    modelProblem,
    nextChoice,
    runChoiceOf,
    selectChoice,
    type AgentChoice,
  } from '#lib/chat/agentChoices.js';
  import { chatThreads } from '#lib/chat/chatState.js';
  import { defaultModel } from '#lib/chat/defaultModel.svelte.js';
  import { threadEntries } from '#lib/chat/messages.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { chatStore } from '#lib/editor/shared.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import { formatTime } from '#lib/format.js';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Composer from './Composer.svelte';
  import MessageList from './MessageList.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import ThreadList from './ThreadList.svelte';

  const session = editorSession();
  // The editor's one chat store, started by the editor page; quick edits read the same one.
  const store = chatStore();

  /** The open thread; null for a new chat. */
  let selected = $state<string | null>(null);
  let chosen = false;
  let listing = $state(false);
  let busy = $state(false);
  /** Asked for with the next request only: a second pass takes more time and tokens. */
  let doubleCheck = $state(false);
  let actionError = $state<string | null>(null);
  let scroller = $state<HTMLDivElement>();

  const threads = $derived(chatThreads(store.data, session.project?.branch));
  const thread = $derived(threads.find((t) => t.id === selected));
  const entries = $derived(thread ? threadEntries(thread, store.data.events) : []);
  const asking = $derived(thread?.question);
  const elsewhere = $derived(threads.find((t) => t.question && t.id !== selected));

  const choices = $derived(agentChoices(store.hosts));
  const pinned = $derived(session.project?.chatModel);
  const picked = $derived(nextChoice(choices, pinned));
  const defaultKey = $derived(
    defaultModel.choice
      ? selectChoice(choices, undefined, defaultModel.choice).choice?.key
      : undefined
  );
  const problem = $derived(modelProblem(picked, pinned));
  const effort = $derived(session.project?.chatModel?.effort);
  const run = $derived(picked.choice && runChoiceOf(picked.choice, effort));

  // Open the latest conversation once the store has read them, unless the editor already chose.
  $effect(() => {
    if (store.loading || chosen) return;
    chosen = true;
    selected = threads[0]?.id ?? null;
  });

  // Follow new lines while the editor is at the bottom.
  let follow = true;
  $effect(() => {
    void entries;
    if (follow) void tick().then(() => scroller && (scroller.scrollTop = scroller.scrollHeight));
  });

  function open(id: string | null) {
    chosen = true;
    selected = id;
    listing = false;
    actionError = null;
    follow = true;
  }

  async function act(action: () => Promise<unknown>) {
    busy = true;
    actionError = null;
    try {
      await action();
    } catch (e) {
      actionError = engineError(e);
    } finally {
      busy = false;
    }
  }

  async function send(text: string) {
    follow = true;
    if (asking) return store.answer(asking, text);
    if (!run) throw new Error('Choose a model first.');
    const task = await store.send(
      text,
      run,
      {
        version: session.timeline?.version,
        playhead: session.playhead,
        range: session.range,
        clipIds: session.selectedClipIds,
      },
      { threadId: thread?.id, doubleCheck }
    );
    doubleCheck = false;
    open(task.context.threadId ?? task.id);
  }

  function choose(choice: AgentChoice, nextEffort: string | undefined) {
    const chatModel = runChoiceOf(choice, nextEffort);
    void act(async () => {
      await engine.updateProject(session.projectId, { chatModel });
      await session.refresh();
    });
  }

  function retry(task: Task) {
    void act(async () => {
      const next = await store.retry(task, run);
      open(next.context.threadId ?? next.id);
    });
  }

  function show(change: Change) {
    const range = change.ranges[0];
    session.range = { start: range.start, end: range.end };
    session.seek(range.start);
  }
</script>

<section aria-label="Assistant" class="flex h-full min-h-0 flex-col gap-2 p-2">
  <header class="flex items-center gap-2">
    <button
      type="button"
      class="btn-sm btn-ghost"
      aria-pressed={listing}
      onclick={() => (listing = !listing)}
    >
      <Icon name="message-square-text" size={14} /> Chats
    </button>
    <h2 class="min-w-0 flex-1 truncate text-control font-semibold">
      {thread?.title ?? 'New chat'}
    </h2>
    <button type="button" class="btn-sm" onclick={() => open(null)}>
      <Icon name="plus" size={14} /> New
    </button>
  </header>

  {#if store.error}
    <ErrorState message={store.error} onretry={() => void store.load()} />
  {/if}

  <div
    bind:this={scroller}
    class="min-h-0 flex-1 overflow-y-auto"
    onscroll={(e) => {
      const el = e.currentTarget;
      follow = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
    }}
  >
    {#if store.loading}
      <p class="text-meta text-fg-3" role="status">Loading chats</p>
    {:else if listing}
      <ThreadList {threads} selected={thread?.id} onselect={open} />
    {:else if thread}
      <MessageList
        projectId={session.projectId}
        {entries}
        events={store.data.events}
        {busy}
        onanswer={(task, text) => void act(() => store.answer(task, text))}
        oncancel={(task) => void act(() => store.cancel(task))}
        onretry={retry}
        onshow={show}
      />
    {:else}
      <EmptyState
        icon="bot"
        title="Ask for an edit"
        description="Say what to change. The assistant edits the video and you review the result."
      />
    {/if}
  </div>

  {#if elsewhere}
    <button type="button" class="btn-sm chip-warn" onclick={() => open(elsewhere.id)}>
      A question is waiting in another chat
    </button>
  {/if}
  {#if actionError}<p class="text-meta text-danger-text" role="alert">{actionError}</p>{/if}

  {#if !asking}
    <div class="flex flex-wrap items-center gap-1">
      {#if session.range}
        <button
          type="button"
          class="chip chip-accent"
          aria-label="Remove the marked range from the message"
          onclick={() => (session.range = null)}
        >
          Range {formatTime(session.range.start)} to {formatTime(session.range.end)}
          <Icon name="x" size={12} />
        </button>
      {:else}
        <span class="chip">At {formatTime(session.playhead)}</span>
      {/if}
      {#if session.selectedClipIds.length}
        <span class="chip">{session.selectedClipIds.length} selected</span>
      {/if}
      <button
        type="button"
        role="switch"
        class="chip {doubleCheck ? 'chip-accent' : ''}"
        aria-checked={doubleCheck}
        title="When the edit is done, the assistant watches it again and fixes what it finds. Takes more time and tokens."
        onclick={() => (doubleCheck = !doubleCheck)}
      >
        <Icon name="list-checks" size={12} /> Double-check
      </button>
    </div>
    {#if store.hostsError}
      <p class="text-meta text-danger-text" role="alert">{store.hostsError}</p>
    {:else if choices.length}
      {#if problem}<p class="text-meta text-warn-text">{problem} Choose a model.</p>{/if}
      <ModelPicker {choices} selected={picked.choice} {defaultKey} {effort} onchange={choose} />
    {:else if store.hostsLoaded}
      <p class="text-meta text-fg-2">
        No assistant is connected. <a class="underline" href="/settings">Set one up in Settings</a>.
      </p>
    {/if}
  {/if}

  <!-- The skills list is large: it is read when the composer is first used, not when the editor opens. -->
  <div class="contents" onfocusin={() => void store.wantSkills()}>
    <Composer
      skills={store.skills}
      placeholder={asking ? 'Answer the question' : thread ? 'Reply' : 'Describe an edit'}
      sendLabel={asking ? 'Answer' : 'Send'}
      disabled={busy || (!asking && !run)}
      onsend={send}
    />
  </div>
</section>
