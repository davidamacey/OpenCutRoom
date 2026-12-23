<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { startHandoff } from './api.js';
  import JobStatus from './JobStatus.svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';

  let { projectId, version, mix }: { projectId: string; version: string; mix: string } = $props();

  let processedAudio = $state(false);
  const run = new JobFollower();
  onDestroy(() => run.stop());
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="handoff-title">
  <h2 id="handoff-title" class="text-title font-semibold">Final Cut handoff</h2>
  <p class="text-body text-fg-2">
    A folder with the timeline and copies of its footage, in the exports folder. It also holds
    timeline files for DaVinci Resolve and Premiere Pro.
  </p>
  <label class="flex items-center gap-2 text-body">
    <input type="checkbox" bind:checked={processedAudio} />
    Include processed audio
  </label>
  <button
    type="button"
    class="btn btn-primary self-start"
    aria-disabled={run.active}
    onclick={() =>
      run.start(() =>
        startHandoff(projectId, { version, branch: mix, processed_audio: processedAudio })
      )}
  >
    <Icon name="folder-open" /> Create folder
  </button>
  <JobStatus {run} label="Handoff progress" />
</section>
