<!-- A job that ends in a change to review: its progress or failure, then `done` with the way to the Review tab. -->
<script lang="ts">
  import type { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import type { EditorSession } from '#lib/editor/session.svelte.js';
  import JobProgress from './JobProgress.svelte';

  let {
    run,
    done,
    session,
  }: { run: JobFollower; done: string | null; session: Pick<EditorSession, 'panel'> } = $props();
</script>

<JobProgress {run} />
{#if done}
  <div class="flex flex-wrap items-center gap-2" role="status">
    <p class="text-body">{done}</p>
    <button type="button" class="btn-sm" onclick={() => (session.panel = 'review')}>
      Open Review
    </button>
  </div>
{/if}
