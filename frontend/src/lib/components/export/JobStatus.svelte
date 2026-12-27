<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { resultLines, resultWarnings } from './results.js';

  let { run, label }: { run: JobFollower; label: string } = $props();

  const STATES = {
    queued: 'Waiting to start',
    running: 'Working',
    succeeded: 'Done',
    failed: 'Failed',
    cancelled: 'Cancelled',
  };
  const warnings = $derived(resultWarnings(run.job?.result));
</script>

{#if run.error}
  <ErrorState message={run.error} />
{/if}
{#if run.job}
  <div class="flex flex-col gap-2" aria-live="polite">
    <div class="flex flex-wrap items-center gap-2">
      <span class={['chip', run.job.state === 'succeeded' && 'chip-success']}>
        {STATES[run.job.state]}
      </span>
      {#if run.job.message && run.active}
        <span class="min-w-0 text-meta break-words text-fg-2">{run.job.message}</span>
      {/if}
      {#if run.active}
        <button type="button" class="btn-sm ml-auto" onclick={() => run.cancel()}>
          <Icon name="x" size={14} /> Cancel
        </button>
      {/if}
    </div>
    {#if run.active}
      <progress class="progress" value={run.job.progress} max="1" aria-label={label}></progress>
    {/if}
    {#if run.job.state === 'failed'}
      <ErrorState message={run.job.error ?? 'The export failed.'} />
    {/if}
    {#each resultLines(run.job.result) as line (line)}
      <p class="text-body break-words">{line}</p>
    {/each}
    {#if warnings.length}
      <ul
        class="rounded-control border border-warn-line bg-warn-soft px-3 py-2 text-meta text-warn-text"
        aria-label="Warnings"
      >
        {#each warnings as warning (warning)}
          <li class="break-words">{warning}</li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}
