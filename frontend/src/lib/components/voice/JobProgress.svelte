<!-- The state of a voice job: a progress bar with Cancel while it runs, the reason when it failed. -->
<script lang="ts">
  import type { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import ErrorState from '../ui/ErrorState.svelte';

  let { run }: { run: JobFollower } = $props();
</script>

{#if run.active}
  <div class="flex items-center gap-2" role="status">
    <progress class="min-w-0 flex-1" max="1" value={run.progress} aria-label="Progress"></progress>
    <span class="truncate text-meta">{run.job?.message ?? 'Waiting'}</span>
    <button type="button" class="btn-sm" disabled={!run.job} onclick={() => void run.cancel()}>
      Cancel
    </button>
  </div>
{:else if run.error}
  <ErrorState message={run.error} />
{/if}
