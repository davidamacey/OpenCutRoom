<!-- A local model with an Anthropic-style API, for example vLLM. Nothing sent to it leaves this network. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { errorText, settingsApi, type Assistant } from './api.js';
  import { urlError } from './forms.js';

  let { assistant, onchange }: { assistant: Assistant; onchange: (assistant: Assistant) => void } =
    $props();

  const fieldId = $props.id();
  // Filled once and after saving: the Claude sign-in replaces `assistant` while this form is being typed into.
  let url = $state(untrack(() => assistant.local.url ?? ''));
  let images = $state(untrack(() => assistant.local.inputs.includes('image')));
  let busy = $state(false);
  let error = $state('');

  const invalid = $derived(urlError(url));
  const dirty = $derived(
    url.trim() !== (assistant.local.url ?? '') ||
      images !== assistant.local.inputs.includes('image')
  );

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || invalid || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.saveLocalModel({
        url: url.trim(),
        inputs: images ? ['text', 'image'] : ['text'],
      });
      url = next.local.url ?? '';
      images = next.local.inputs.includes('image');
      onchange(next);
      toast.success('Local model saved');
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <h3 class="text-title font-semibold">Local model</h3>
  <p class="text-meta text-fg-2">
    Runs on your own hardware. Leave the address empty to use none. Saving restarts the assistant.
  </p>
  <div>
    <label class="label" for="{fieldId}-url">Address</label>
    <input
      id="{fieldId}-url"
      class="input"
      type="url"
      autocomplete="off"
      bind:value={url}
      aria-invalid={!!invalid}
    />
    {#if invalid}
      <p class="mt-1 text-meta text-danger-text">{invalid}</p>
    {/if}
  </div>
  <fieldset>
    <legend class="label">The model takes</legend>
    <label class="flex items-center gap-2 text-control">
      <input type="checkbox" checked disabled /> Text
    </label>
    <label class="mt-1 flex items-center gap-2 text-control">
      <input type="checkbox" bind:checked={images} /> Images, so it can look at frames
    </label>
  </fieldset>
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || !!invalid || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
