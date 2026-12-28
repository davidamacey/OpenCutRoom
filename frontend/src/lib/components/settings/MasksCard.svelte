<!-- The service that finds and follows a subject in a clip: its address, and whether masks can be made now. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import type { MaskStatus } from '#lib/api/generated/types.gen.js';
  import { errorMessage } from '#lib/api/http.js';
  import { maskStatus } from '#lib/masks/api.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { settingsApi, type Settings } from './api.js';
  import { urlError } from './forms.js';

  let { settings, onsaved }: { settings: Settings; onsaved: (settings: Settings) => void } =
    $props();

  const fieldId = $props.id();
  // Filled once and after this card's own save, so another card's save leaves an unsaved address alone.
  let address = $state(untrack(() => settings.masks_url ?? ''));
  let busy = $state(false);
  let error = $state('');
  let status = $state.raw<MaskStatus | null>(null);
  let statusError = $state('');

  const invalid = $derived(urlError(address));
  const dirty = $derived(address.trim() !== (settings.masks_url ?? ''));

  async function check() {
    statusError = '';
    try {
      status = await maskStatus();
    } catch (e) {
      status = null;
      statusError = errorMessage(e);
    }
  }
  void check();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || invalid || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.saveSettings({ masks_url: address.trim() });
      address = next.masks_url ?? '';
      onsaved(next);
      toast.success('Mask service saved');
      await check();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <p class="text-meta text-fg-3">
    Finds a person or a thing in a clip and follows it, to cut it out or to blur or grade only it.
    The clip’s file is sent to this address, so use a service on your own computers.
  </p>
  <div>
    <label class="label" for="{fieldId}-url">Mask service address</label>
    <input
      id="{fieldId}-url"
      class="input"
      type="url"
      autocomplete="off"
      aria-invalid={!!invalid}
      aria-describedby={invalid ? `${fieldId}-error` : undefined}
      bind:value={address}
    />
    {#if invalid}
      <p id="{fieldId}-error" class="mt-1 text-meta text-danger-text">{invalid}</p>
    {/if}
  </div>
  <p role="status" class="text-meta {status?.ready ? 'text-success-text' : 'text-fg-2'}">
    {#if statusError}
      {statusError}
    {:else if status?.ready}
      Ready. Masks are made by {status.abilities?.model ?? 'this service'}.
    {:else if status}
      {status.reason ?? 'AI masks are off.'}
    {/if}
  </p>
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || !!invalid || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
