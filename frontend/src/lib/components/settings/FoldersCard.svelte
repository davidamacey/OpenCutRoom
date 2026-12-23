<!-- Where films are written, and how server paths are rewritten for Final Cut on the Mac. -->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { untrack } from 'svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { settingsApi, type Settings } from './api.js';
  import { filmsError, folderDraft, folderError, folderPatch } from './forms.js';

  let { settings, onsaved }: { settings: Settings; onsaved: (settings: Settings) => void } =
    $props();

  const fieldId = $props.id();
  // Filled once and after this card's own save, so another card's save leaves unsaved edits alone.
  let draft = $state(untrack(() => folderDraft(settings)));
  let busy = $state(false);
  let error = $state('');

  const invalid = $derived(folderError(draft));
  const filmsInvalid = $derived(filmsError(draft.films_dir));
  const patch = $derived(folderPatch(settings, draft));
  const dirty = $derived(Object.keys(patch).length > 0);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || invalid || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.saveSettings(patch);
      draft = folderDraft(next);
      onsaved(next);
      toast.success('Folders saved');
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <div>
    <label class="label" for="{fieldId}-films">Films folder</label>
    <input
      id="{fieldId}-films"
      class="input"
      autocomplete="off"
      aria-invalid={!!filmsInvalid}
      aria-describedby="{filmsInvalid ? `${fieldId}-films-error ` : ''}{fieldId}-films-hint"
      bind:value={draft.films_dir}
    />
    {#if filmsInvalid}
      <p id="{fieldId}-films-error" class="mt-1 text-meta text-danger-text" role="alert">
        {filmsInvalid}
      </p>
    {/if}
    <p id="{fieldId}-films-hint" class="mt-1 text-meta text-fg-3">
      Finished films go here. Use a folder of its own, never a photo folder.
    </p>
  </div>

  <fieldset class="flex flex-col gap-2">
    <legend class="label">Final Cut path map</legend>
    <p class="text-meta text-fg-3">
      The handoff names media by path. The start of each path is replaced so the Mac can find it.
    </p>
    <div>
      <label class="label" for="{fieldId}-from">On this server</label>
      <input
        id="{fieldId}-from"
        class="input"
        autocomplete="off"
        bind:value={draft.fcp_path_from}
      />
    </div>
    <div>
      <label class="label" for="{fieldId}-to">On the Mac</label>
      <input id="{fieldId}-to" class="input" autocomplete="off" bind:value={draft.fcp_path_to} />
    </div>
  </fieldset>

  {#if !filmsInvalid && (invalid || error)}
    <p class="text-meta break-words text-danger-text" role="alert">{invalid || error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || !!invalid || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
