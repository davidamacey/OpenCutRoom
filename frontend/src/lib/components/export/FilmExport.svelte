<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { startFilm, type Quality } from './api.js';
  import JobStatus from './JobStatus.svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';

  let { projectId, version }: { projectId: string; version: string } = $props();

  // Scarlet's three levels and its words for them.
  const LEVELS: { value: Quality; label: string; hint: string }[] = [
    {
      value: 'compressed',
      label: 'Compressed',
      hint: 'A smaller file for sharing a draft. Softer picture.',
    },
    {
      value: 'high',
      label: 'High',
      hint: 'Looks the same as the original, in a smaller file.',
    },
    {
      value: 'original',
      label: 'Original quality',
      hint: 'Matches the original footage, for re-editing or grading. About the size of the original.',
    },
  ];

  let quality = $state<Quality>('high');
  let ingest = $state(true);
  const run = new JobFollower();
  onDestroy(() => run.stop());

  const hint = $derived(LEVELS.find((level) => level.value === quality)?.hint);
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="film-title">
  <h2 id="film-title" class="text-title font-semibold">Film (MP4)</h2>
  <Segmented
    label="Quality"
    showLabel
    options={LEVELS}
    value={quality}
    onchange={(value) => (quality = value as Quality)}
  />
  <p class="text-meta text-fg-2">{hint}</p>
  <label class="flex items-center gap-2 text-body">
    <input type="checkbox" bind:checked={ingest} />
    Send to OpenProcessor
  </label>
  <button
    type="button"
    class="btn btn-primary self-start"
    aria-disabled={run.active}
    onclick={() => run.start(() => startFilm(projectId, { version, quality, ingest }))}
  >
    <Icon name="download" /> Export film
  </button>
  <JobStatus {run} label="Film export progress" />
</section>
