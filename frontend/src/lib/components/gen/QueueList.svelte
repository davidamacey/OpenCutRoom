<!-- The project's generation jobs, with cancel while they run and retry after they fail. -->
<script lang="ts">
  import SoundResults from './SoundResults.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { isActive } from '#lib/gen/jobs.js';
  import { soundResult } from '#lib/gen/sound.js';
  import type { GenQueue } from '#lib/gen/queue.svelte.js';
  import type { JobState } from '#lib/gen/types.js';

  let { queue }: { queue: GenQueue } = $props();

  const rows = $derived(
    queue.jobs.map((job) => ({
      job,
      request: queue.request(job.id),
      made: soundResult(job),
    }))
  );
  /** Only the newest music is measured by itself: each reading is work for the engine. */
  const newestMusic = $derived(rows.find((r) => r.made?.sound === 'music')?.job.id);
  const KIND: Record<string, string> = { gen_video: 'A video', gen_sound: 'A sound' };

  const CHIP: Record<JobState, string> = {
    queued: 'chip',
    running: 'chip chip-accent',
    succeeded: 'chip chip-success',
    failed: 'chip chip-danger',
    cancelled: 'chip chip-warn',
  };
  const WORD: Record<JobState, string> = {
    queued: 'Queued',
    running: 'Running',
    succeeded: 'Done',
    failed: 'Failed',
    cancelled: 'Cancelled',
  };
</script>

<section aria-label="Queue" class="flex flex-col gap-2">
  <h2 class="text-title font-semibold">Queue</h2>
  {#if queue.error}
    <ErrorState message={queue.error} onretry={() => queue.refresh()} />
  {/if}
  {#if queue.jobs.length === 0 && !queue.error}
    <EmptyState title="Nothing generated yet" icon="wand-sparkles" />
  {/if}
  <ul class="flex flex-col gap-2">
    {#each rows as { job, request, made } (job.id)}
      <li class="surface flex flex-col gap-1 p-3">
        <div class="flex items-start justify-between gap-2">
          <p class="min-w-0 flex-1 text-body break-words">
            {request?.params.prompt ?? made?.prompt ?? KIND[job.kind] ?? 'A picture'}
          </p>
          <span class={CHIP[job.state]}>{WORD[job.state]}</span>
        </div>
        {#if isActive(job)}
          <progress class="progress" max="1" value={job.progress} aria-label="Progress"></progress>
          <div class="flex items-center justify-between gap-2">
            <span class="text-meta text-fg-2">{job.message ?? 'Waiting'}</span>
            <button type="button" class="btn-sm" onclick={() => queue.cancel(job.id)}>
              <Icon name="x" size={14} /> Cancel
            </button>
          </div>
        {:else if job.state !== 'succeeded'}
          <div class="flex items-center justify-between gap-2">
            <span class="min-w-0 text-meta break-words text-fg-2">{job.error ?? ''}</span>
            {#if request}
              <button type="button" class="btn-sm" onclick={() => queue.retry(job.id)}>
                <Icon name="refresh-cw" size={14} /> Retry
              </button>
            {/if}
          </div>
        {/if}
        {#if made}
          <SoundResults
            result={made}
            measure={job.id === newestMusic}
            asked={request && 'sound' in request.params ? request.params.bpm : null}
          />
        {/if}
      </li>
    {/each}
  </ul>
</section>
