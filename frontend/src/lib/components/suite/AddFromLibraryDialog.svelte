<!-- Pick from the library and copy the picks into the open project. The copy is a job; the bin follows it. -->
<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import type { Job } from '#lib/api/jobs.js';
  import { suite } from '#lib/suite/api.js';
  import { LibrarySelection } from '#lib/suite/selection.svelte.js';
  import LibraryPicker from './LibraryPicker.svelte';
  import PickCount from './PickCount.svelte';

  let {
    projectId,
    onclose,
    onqueued,
  }: {
    projectId: string;
    onclose: () => void;
    onqueued: (job: Job) => void;
  } = $props();

  const selection = new LibrarySelection();
  let adding = $state(false);
  let failure = $state<string | null>(null);

  async function add() {
    if (!selection.ready || adding) return;
    adding = true;
    failure = null;
    try {
      const { job } = await suite.pull(projectId, selection.request());
      onqueued(job);
      onclose();
    } catch (error) {
      failure = errorMessage(error);
    } finally {
      adding = false;
    }
  }
</script>

<Modal title="Add from the library" wide {onclose}>
  <LibraryPicker {selection}>
    {#snippet footer()}
      <p class="text-meta text-fg-3">
        Picked moments and memories are also proposed on the timeline, for you to review.
      </p>
      {#if failure}<ErrorState message={failure} />{/if}
      <div class="flex flex-wrap items-center justify-end gap-2">
        <PickCount {selection} />
        <button
          type="button"
          class="btn btn-primary"
          disabled={!selection.ready || adding}
          onclick={add}
        >
          {adding ? 'Adding' : 'Add to project'}
        </button>
      </div>
    {/snippet}
  </LibraryPicker>
</Modal>
