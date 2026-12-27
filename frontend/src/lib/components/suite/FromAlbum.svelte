<!-- Pick from an OpenProcessor library (an album, a search or a memory) and make a project of it. -->
<script lang="ts">
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { engineError } from '#lib/engine/client.js';
  import { createFromLibrary } from '#lib/suite/create.js';
  import { LibrarySelection } from '#lib/suite/selection.svelte.js';
  import LibraryPicker from './LibraryPicker.svelte';
  import PickCount from './PickCount.svelte';

  let { oncreated }: { oncreated: (projectId: string) => void } = $props();

  const selection = new LibrarySelection();
  let name = $state('');
  let creating = $state(false);
  let createError = $state<string | null>(null);

  async function create() {
    if (!selection.ready || creating) return;
    creating = true;
    createError = null;
    try {
      oncreated(await createFromLibrary(name.trim() || selection.suggested, selection.request()));
    } catch (error) {
      createError = engineError(error);
    } finally {
      creating = false;
    }
  }
</script>

<LibraryPicker {selection}>
  {#snippet footer()}
    {#if createError}<ErrorState message={createError} />{/if}
    <div class="flex flex-wrap items-end gap-2">
      <label class="min-w-48 flex-1">
        <span class="label">Project name</span>
        <input class="input" placeholder={selection.suggested} maxlength="200" bind:value={name} />
      </label>
      <PickCount {selection} />
      <button
        type="button"
        class="btn btn-primary"
        disabled={!selection.ready || creating}
        onclick={create}
      >
        {creating ? 'Creating' : 'Create project'}
      </button>
    </div>
  {/snippet}
</LibraryPicker>
