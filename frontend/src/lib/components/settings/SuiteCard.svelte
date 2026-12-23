<!-- One suite service: its address, its write-only key and whether cutroom can reach it. -->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { untrack, type Snippet } from 'svelte';
  import type { ServiceCheck } from '#lib/api/generated/index.js';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { settingsApi, type ServiceStatus, type Settings, type SuiteId } from './api.js';
  import { losesKey, reach, suiteDraft, suitePatch, typedSuiteValues, urlError } from './forms.js';
  import { TypedTest } from './typedTest.svelte.js';

  let {
    id,
    name,
    unlocks,
    settings,
    status,
    onsaved,
    children,
  }: {
    id: SuiteId;
    name: string;
    unlocks: string;
    settings: Settings;
    status: ServiceStatus | undefined;
    onsaved: (settings: Settings) => void;
    children?: Snippet;
  } = $props();

  const fieldId = $props.id();
  // The draft is the user's: it is filled once and after this card's own save, so another card's save leaves it alone.
  let draft = $state(untrack(() => suiteDraft(settings, id)));
  let busy = $state(false);
  let error = $state('');

  const invalid = $derived(urlError(draft.url));
  const patch = $derived(suitePatch(settings, id, draft));
  const dirty = $derived(Object.keys(patch).length > 0);
  const reachability = $derived(reach(status));
  const keyGoes = $derived(losesKey(settings[`${id}_key_set`], settings[`${id}_url`] ?? '', draft));
  const chip = { ok: 'chip-success', down: 'chip-danger', off: '', unknown: '' };
  const typed = $derived(typedSuiteValues(settings, id, draft));
  const tester = new TypedTest<ServiceCheck>();
  const found = $derived(tester.found(typed));

  function test() {
    const values = typed;
    void tester.run(values, () => settingsApi.check({ service: id, ...values }));
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || invalid || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await settingsApi.saveSettings(patch);
      draft = suiteDraft(next, id);
      onsaved(next);
      toast.success(`${name} saved`);
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">{name}</h3>
    <span class="chip {chip[reachability.state]} whitespace-normal">{reachability.label}</span>
  </div>
  <p class="text-meta {reachability.state === 'ok' ? 'text-fg-2' : 'text-fg-3'}">{unlocks}</p>

  <div>
    <label class="label" for="{fieldId}-url">Address</label>
    <input
      id="{fieldId}-url"
      class="input"
      type="url"
      autocomplete="off"
      bind:value={draft.url}
      aria-invalid={!!invalid}
    />
    {#if invalid}
      <p class="mt-1 text-meta text-danger-text">{invalid}</p>
    {/if}
  </div>

  <div>
    <label class="label" for="{fieldId}-key">Key</label>
    <input
      id="{fieldId}-key"
      class="input"
      type="password"
      autocomplete="new-password"
      placeholder={settings[`${id}_key_set`] ? 'Saved. Type to replace it.' : 'Paste a key'}
      disabled={draft.removeKey}
      bind:value={draft.key}
    />
    {#if keyGoes}
      <p class="mt-1 text-meta text-warn-text">
        Saving a new address removes the saved key. Type the key again to keep using one.
      </p>
    {/if}
    {#if settings[`${id}_key_set`]}
      <label class="mt-1.5 flex items-center gap-2 text-meta text-fg-2">
        <input type="checkbox" bind:checked={draft.removeKey} />
        Remove the saved key
      </label>
    {/if}
  </div>

  <div class="flex flex-wrap items-center gap-2">
    <button
      type="button"
      class="btn-sm"
      disabled={!draft.url.trim() || !!invalid || tester.busy}
      onclick={test}
    >
      <Icon name={tester.busy ? 'loader-circle' : 'refresh-cw'} />
      {tester.busy ? 'Testing' : 'Test'}
    </button>
    {#if found?.error}
      <span class="text-meta break-words text-danger-text" role="alert">{found.error}</span>
    {:else if found?.result}
      <span
        class="text-meta break-words {found.result.ok ? 'text-success-text' : 'text-warn-text'}"
        role="status"
      >
        {found.result.message}
      </span>
    {/if}
  </div>

  {@render children?.()}

  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || !!invalid || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
