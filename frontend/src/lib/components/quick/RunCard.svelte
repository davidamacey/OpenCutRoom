<!-- One run of a quick action: the same lines as in the chat, and the versions it started on other mixes. -->
<script lang="ts">
  import type { Task, TaskEvent, Thread } from '@scarlet/shared';
  import type { Change } from '@scarlet/timeline';
  import { threadEntries } from '#lib/chat/messages.js';
  import { runState } from '#lib/quick/runs.js';
  import MessageList from '#lib/components/chat/MessageList.svelte';

  let {
    label,
    thread,
    open,
    projectId,
    events,
    mixes,
    busy,
    onanswer,
    oncancel,
    onretry,
    onshow,
  }: {
    label: string;
    thread: Thread;
    open: boolean;
    projectId: string;
    events: Record<string, TaskEvent[]>;
    mixes: Task[];
    busy: boolean;
    onanswer: (task: Task, text: string) => void;
    oncancel: (task: Task) => void;
    onretry: (task: Task) => void;
    onshow: (change: Change) => void;
  } = $props();

  const state = $derived(runState(thread));
  const MIX_WORDS: Record<Task['state'], string> = {
    queued: 'queued',
    claimed: 'starting',
    running: 'working',
    waiting_for_user: 'waiting for your answer in that mix',
    done: 'done',
    failed: 'failed',
    cancelled: 'stopped',
  };
</script>

<details class="surface p-2" {open}>
  <summary class="flex cursor-pointer items-center gap-2">
    <span class="min-w-0 flex-1 truncate text-control">{label}</span>
    <span class="chip {state.chip}">{state.label}</span>
  </summary>
  <div class="mt-2 flex flex-col gap-2">
    <MessageList
      {projectId}
      entries={threadEntries(thread, events)}
      {events}
      {busy}
      {onanswer}
      {oncancel}
      {onretry}
      {onshow}
    />
    {#each mixes as task (task.id)}
      <p class="text-meta text-fg-2">Mix {task.context.branch}: {MIX_WORDS[task.state]}</p>
    {/each}
    {#if thread.question}
      <p class="text-meta text-fg-3">For any other answer, reply in the chat.</p>
    {/if}
  </div>
</details>
