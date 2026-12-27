<!-- One provider the assistant runs through Claude Code: its address or key, a switch, and a test. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { errorMessage } from '#lib/api/http.js';
  import { TypedTest } from '../typedTest.svelte.js';
  import { losesKey, urlError } from '../forms.js';
  import CheckLine from './CheckLine.svelte';
  import { aiApi, type AssistantView, type ProviderCheck } from './api.js';
  import {
    TONE_CLASS,
    checkChip,
    configured,
    keySet,
    providerDraft,
    providerPatch,
    testable,
    typedValues,
    type CardSpec,
  } from './forms.js';
  import { LEAST_COMPACT_TOKENS, localFields, reportedContext, tokensError } from './limits.js';

  let {
    spec,
    view,
    check,
    testing,
    onchange,
    ontest,
  }: {
    spec: CardSpec;
    view: AssistantView;
    check: ProviderCheck | undefined;
    testing: boolean;
    onchange: (view: AssistantView) => void;
    ontest: () => void;
  } = $props();

  const fieldId = $props.id();
  // The draft is the owner's: filled once and after this card's own save, so another card's save leaves it alone.
  let draft = $state(untrack(() => providerDraft(view, spec.id)));
  let busy = $state(false);
  let error = $state('');

  const invalid = $derived(spec.url ? urlError(draft.url) : '');
  const isSet = $derived(configured(view, spec.id));
  const chip = $derived(checkChip(check, isSet));
  const hasKey = $derived(keySet(view, spec.id));
  const keyGoes = $derived(losesKey(hasKey, providerDraft(view, spec.id).url, draft));
  // Untouched, the card tests what is saved (and its chip follows). With something typed, it tests that instead.
  const typed = $derived(typedValues(view, spec.id, draft));
  const isTyped = $derived(Object.keys(typed).length > 0);
  const typedTest = new TypedTest<ProviderCheck>();
  const typedFound = $derived(typedTest.found(typed));
  const shown = $derived(isTyped ? typedFound?.result : check);
  const models = $derived(shown?.models ?? []);
  const patch = $derived(providerPatch(view, spec.id, draft, models));
  const dirty = $derived(Object.keys(patch).length > 0);
  const fields = $derived(localFields(view, draft, models));
  const reported = $derived(reportedContext(draft.model, models));
  const contextError = $derived(spec.inputs ? tokensError(fields.context) : '');
  const compactError = $derived(tokensError(draft.compact, LEAST_COMPACT_TOKENS));
  const refused = $derived(!!(invalid || contextError || compactError));

  function test() {
    if (!isTyped) return ontest();
    const values = typed;
    void typedTest.run(values, () => aiApi.check({ provider: spec.id, ...values }));
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || refused || !dirty) return;
    busy = true;
    error = '';
    try {
      const next = await aiApi.save(patch);
      draft = providerDraft(next, spec.id);
      onchange(next);
      toast.success(`${spec.title} saved. The assistant restarted.`);
      if (configured(next, spec.id)) ontest();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="surface flex flex-col gap-3 p-4" onsubmit={save}>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">{spec.title}</h3>
    <div class="flex flex-wrap gap-1.5">
      <span class="chip {spec.local ? 'chip-accent' : ''}">{spec.local ? 'Local' : 'Cloud'}</span>
      <span class="chip {TONE_CLASS[chip.tone]} whitespace-normal">{chip.label}</span>
    </div>
  </div>
  <p class="text-meta text-fg-2">{spec.blurb}</p>

  {#if spec.url}
    <div>
      <label class="label" for="{fieldId}-url">{spec.url.label}</label>
      <input
        id="{fieldId}-url"
        class="input"
        type="url"
        autocomplete="off"
        placeholder={spec.url.placeholder}
        bind:value={draft.url}
        aria-invalid={!!invalid}
      />
      {#if invalid}
        <p class="mt-1 text-meta text-danger-text">{invalid}</p>
      {/if}
    </div>
  {/if}

  {#if spec.key}
    <div>
      <label class="label" for="{fieldId}-key">Key</label>
      <input
        id="{fieldId}-key"
        class="input"
        type="password"
        autocomplete="new-password"
        placeholder={hasKey ? 'Saved. Type to replace it.' : 'Paste a key'}
        disabled={draft.removeKey}
        bind:value={draft.key}
      />
      {#if keyGoes}
        <p class="mt-1 text-meta text-warn-text">
          Saving a new address removes the saved key. Type the key again to keep using one.
        </p>
      {/if}
      {#if hasKey}
        <label class="mt-1.5 flex items-center gap-2 text-meta text-fg-2">
          <input type="checkbox" bind:checked={draft.removeKey} />
          Remove the saved key
        </label>
      {/if}
    </div>
  {/if}

  {#if spec.model}
    <div>
      <label class="label" for="{fieldId}-model">Model</label>
      <input
        id="{fieldId}-model"
        class="input"
        autocomplete="off"
        list="{fieldId}-models"
        placeholder="Chosen in the chat"
        bind:value={draft.model}
      />
      <datalist id="{fieldId}-models">
        {#each models as model (model.id)}
          <option value={model.id}>{model.label ?? model.id}</option>
        {/each}
      </datalist>
    </div>
  {/if}

  {#if spec.inputs}
    <fieldset>
      <legend class="label">The model takes</legend>
      <label class="flex items-center gap-2 text-control">
        <input type="checkbox" checked disabled /> Text
      </label>
      <label class="mt-1 flex items-center gap-2 text-control">
        <input
          type="checkbox"
          checked={fields.images}
          onchange={(event) => (draft.images = event.currentTarget.checked)}
        /> Images, so it can look at frames
      </label>
      <label class="mt-1 flex items-center gap-2 text-control">
        <input
          type="checkbox"
          checked={fields.audio}
          onchange={(event) => (draft.audio = event.currentTarget.checked)}
        /> Audio, so it can be given sound
      </label>
    </fieldset>

    <div>
      <label class="label" for="{fieldId}-context">Context (tokens)</label>
      <input
        id="{fieldId}-context"
        class="input"
        inputmode="numeric"
        autocomplete="off"
        placeholder="Unknown"
        value={fields.context}
        oninput={(event) => (draft.context = event.currentTarget.value)}
        aria-invalid={!!contextError}
      />
      {#if contextError}
        <p class="mt-1 text-meta text-danger-text">{contextError}</p>
      {:else if reported}
        <p class="mt-1 text-meta text-fg-3">The server says {reported}.</p>
      {:else if !fields.context}
        <p class="mt-1 text-meta text-fg-3">
          Claude Code assumes 1000000 tokens for a model it does not know, so long requests to a
          smaller one fail.
        </p>
      {/if}
    </div>

    <div>
      <label class="label" for="{fieldId}-compact">Compact sessions at (tokens)</label>
      <input
        id="{fieldId}-compact"
        class="input"
        inputmode="numeric"
        autocomplete="off"
        placeholder="Left to Claude Code"
        bind:value={draft.compact}
        aria-invalid={!!compactError}
      />
      {#if compactError}
        <p class="mt-1 text-meta text-danger-text">{compactError}</p>
      {/if}
    </div>
  {/if}

  <label class="flex items-center gap-2 text-control">
    <input type="checkbox" bind:checked={draft.enabled} />
    Offer it to the assistant
  </label>

  <CheckLine
    check={shown}
    error={isTyped ? typedFound?.error : undefined}
    busy={testing || typedTest.busy}
    disabled={!!invalid || !testable(view, spec.id, draft)}
    ontest={test}
  />
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
  <div class="flex justify-end">
    <button type="submit" class="btn btn-primary" disabled={!dirty || refused || busy}>
      {busy ? 'Saving' : 'Save'}
    </button>
  </div>
</form>
