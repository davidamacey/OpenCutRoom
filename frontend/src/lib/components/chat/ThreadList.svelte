<!-- Every conversation of the project, most recently active first. -->
<script lang="ts">
  import type { Thread, ThreadStatus } from '@scarlet/shared';

  let {
    threads,
    selected,
    onselect,
  }: { threads: Thread[]; selected: string | undefined; onselect: (id: string) => void } = $props();

  const STATUS: Record<ThreadStatus, [string, string]> = {
    needs_you: ['Needs you', 'chip-warn'],
    working: ['Working', 'chip-accent'],
    done: ['Done', 'chip-success'],
    closed: ['Closed', ''],
  };
</script>

<ul class="flex flex-col gap-1">
  {#each threads as thread (thread.id)}
    <li>
      <button
        type="button"
        class="flex min-h-11 w-full items-center gap-2 rounded-control px-2 py-1.5 text-left hover:bg-surface-2 {thread.id ===
        selected
          ? 'bg-surface-2'
          : ''}"
        aria-current={thread.id === selected}
        onclick={() => onselect(thread.id)}
      >
        <span class="min-w-0 flex-1 truncate text-body">{thread.title}</span>
        <span class="chip {STATUS[thread.status][1]}">{STATUS[thread.status][0]}</span>
      </button>
    </li>
  {/each}
</ul>
