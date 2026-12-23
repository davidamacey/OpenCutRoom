<!--
  One thread's lines. Words from the editor, the engine and models are untrusted and only ever rendered as text.
-->
<script lang="ts">
  import type { Task, TaskEvent } from '@scarlet/shared';
  import type { Change } from '@scarlet/timeline';
  import { questionChoices, type ChatEntry } from '#lib/chat/messages.js';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatTime } from '#lib/format.js';

  let {
    projectId,
    entries,
    events,
    busy,
    onanswer,
    oncancel,
    onretry,
    onshow,
  }: {
    projectId: string;
    entries: ChatEntry[];
    events: Record<string, TaskEvent[]>;
    busy: boolean;
    onanswer: (task: Task, text: string) => void;
    oncancel: (task: Task) => void;
    onretry: (task: Task) => void;
    onshow: (change: Change) => void;
  } = $props();

  const CHANGE_STATE: Record<Change['state'], [string, string]> = {
    proposed: ['Preparing', 'chip-accent'],
    rendering: ['Preparing', 'chip-accent'],
    ready: ['Needs review', 'chip-warn'],
    approved: ['Applied', 'chip-success'],
    rejected: ['Rejected', ''],
    revising: ['Revising', 'chip-accent'],
    failed: ['Failed', 'chip-danger'],
  };
  const TONE = { info: 'text-fg-2', warn: 'text-warn-text', danger: 'text-danger-text' };
</script>

<ol class="flex flex-col gap-2" aria-live="polite">
  {#each entries as entry (entry.key)}
    <li class="min-w-0 break-words whitespace-pre-wrap">
      {#if entry.kind === 'request' || entry.kind === 'answer'}
        <p class="ml-6 rounded-card bg-accent-soft px-3 py-2 text-body">{entry.text}</p>
      {:else if entry.kind === 'reply'}
        <p class="text-body">{entry.text}</p>
      {:else if entry.kind === 'progress'}
        <p class="text-meta text-fg-2">{entry.text}</p>
      {:else if entry.kind === 'export'}
        <p class="text-body">{entry.text}</p>
        <a class="btn-sm" href="/p/{projectId}/export">
          <Icon name="download" size={14} /> Open export
        </a>
      {:else if entry.kind === 'question'}
        <div
          class="rounded-card border px-3 py-2 {entry.pending
            ? 'border-warn-line bg-warn-soft'
            : 'border-line'}"
        >
          <p class="text-body">{entry.text}</p>
          {#if entry.pending}
            <div class="mt-2 flex flex-wrap gap-2">
              {#each questionChoices(entry.task, events[entry.task.id]) as choice (choice)}
                <button
                  type="button"
                  class="btn-sm"
                  disabled={busy}
                  onclick={() => onanswer(entry.task, choice)}
                >
                  {choice}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {:else if entry.kind === 'status'}
        <div class="flex flex-wrap items-center gap-2">
          {#if entry.task.state === 'running' || entry.task.state === 'claimed'}
            <Icon name="loader-circle" size={14} class="animate-spin text-fg-3" />
          {/if}
          <p class="min-w-0 flex-1 text-meta {TONE[entry.tone]}">{entry.text}</p>
          {#if entry.cancel}
            <button
              type="button"
              class="btn-sm"
              disabled={busy}
              onclick={() => oncancel(entry.task)}
            >
              <Icon name="x" size={14} /> Stop
            </button>
          {/if}
          {#if entry.recover}
            <button
              type="button"
              class="btn-sm"
              disabled={busy}
              onclick={() => onretry(entry.task)}
            >
              <Icon name="refresh-cw" size={14} />
              {entry.recover === 'resume' ? 'Resume' : 'Retry'}
            </button>
          {/if}
        </div>
      {:else if entry.kind === 'change'}
        <div class="surface flex flex-col gap-1 p-2">
          <div class="flex items-start gap-2">
            <p class="min-w-0 flex-1 text-body">{entry.change.description}</p>
            <span class="chip {CHANGE_STATE[entry.change.state][1]}">
              {CHANGE_STATE[entry.change.state][0]}
            </span>
          </div>
          {#if entry.change.ranges.length}
            <button type="button" class="btn-sm self-start" onclick={() => onshow(entry.change)}>
              <Icon name="crosshair" size={14} />
              Show at {formatTime(entry.change.ranges[0].start)}
            </button>
          {/if}
        </div>
      {/if}
    </li>
  {/each}
</ol>
