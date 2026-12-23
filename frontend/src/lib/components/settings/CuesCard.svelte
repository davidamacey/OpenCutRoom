<!--
  Editing cues from OpenTranscribe's voice context: off by default. The backend is OpenTranscribe's own API (not its
  engine), read with a service token that has media:read. Emotion is a guess about a person and has its own switch.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { untrack } from 'svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { settingsApi, type Settings } from './api.js';
  import { cuesDraft, cuesPatch, losesKey, urlError } from './forms.js';

  let { settings, onsaved }: { settings: Settings; onsaved: (settings: Settings) => void } =
    $props();

  const fieldId = $props.id();
  let draft = $state(untrack(() => cuesDraft(settings)));
  let busy = $state(false);
  let error = $state('');

  const invalid = $derived(urlError(draft.url));
  const patch = $derived(cuesPatch(settings, draft));
  const dirty = $derived(Object.keys(patch).length > 0);
  const tokenGoes = $derived(
    losesKey(settings.transcribe_backend_token_set, settings.transcribe_backend_url ?? '', {
      url: draft.url,
      key: draft.token,
      removeKey: draft.removeToken,
    })
  );

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || invalid || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.saveSettings(patch);
      draft = cuesDraft(next);
      onsaved(next);
      toast.success('Cues saved');
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <label class="flex items-center gap-2">
    <input type="checkbox" bind:checked={draft.enabled} />
    <span>Show editing cues</span>
  </label>
  <p class="text-meta text-fg-3">
    Sounds, how sentences were said and language changes, from OpenTranscribe. They are hints with
    scores for you and the assistant, never rules.
  </p>
  <div>
    <label class="label" for="{fieldId}-url">OpenTranscribe backend address</label>
    <input
      id="{fieldId}-url"
      class="input"
      autocomplete="off"
      aria-invalid={!!invalid}
      bind:value={draft.url}
    />
  </div>
  <div>
    <label class="label" for="{fieldId}-token">Service token (media:read)</label>
    <input
      id="{fieldId}-token"
      class="input"
      type="password"
      autocomplete="off"
      placeholder={settings.transcribe_backend_token_set ? 'Saved' : ''}
      bind:value={draft.token}
    />
    {#if tokenGoes}
      <p class="mt-1 text-meta text-warn-text">
        Saving a new address removes the saved token. Type the token again to keep using one.
      </p>
    {/if}
    {#if settings.transcribe_backend_token_set}
      <label class="mt-1 flex items-center gap-2 text-meta text-fg-2">
        <input type="checkbox" bind:checked={draft.removeToken} /> Remove the saved token
      </label>
    {/if}
  </div>
  <label class="flex items-center gap-2">
    <input type="checkbox" bind:checked={draft.emotion} />
    <span>Include emotion</span>
  </label>
  <p class="text-meta text-fg-3">
    Emotion is a model's guess about a person. It is off unless you turn it on, and never shown when
    OpenTranscribe holds it back. The assistant sees it too, which may be a cloud model.
  </p>
  {#if invalid || error}
    <p class="text-meta break-words text-danger-text" role="alert">{invalid || error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || !!invalid || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
