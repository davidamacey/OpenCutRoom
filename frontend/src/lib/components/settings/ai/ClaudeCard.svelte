<!--
  Claude Code: run it with the Claude subscription (signed in here, or a token from `claude setup-token`) or with an
  Anthropic API key. Keys and tokens are write-only.
-->
<script lang="ts">
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { errorMessage } from '#lib/api/http.js';
  import { TypedTest } from '../typedTest.svelte.js';
  import ClaudeSignIn from './ClaudeSignIn.svelte';
  import CheckLine from './CheckLine.svelte';
  import { CLAUDE_DOCS } from './labels.js';
  import {
    aiApi,
    type AssistantPatch,
    type AssistantView,
    type ClaudeAuth,
    type ProviderCheck,
  } from './api.js';
  import { TONE_CLASS, claudeChip } from './forms.js';
  import {
    LEAST_COMPACT_TOKENS,
    compactionFields,
    compactionPatch,
    tokensError,
    type CompactionDraft,
  } from './limits.js';

  let {
    view,
    check,
    testing,
    onchange,
    ontest,
  }: {
    view: AssistantView;
    check: ProviderCheck | undefined;
    testing: boolean;
    onchange: (view: AssistantView) => void;
    ontest: () => void;
  } = $props();

  const fieldId = $props.id();
  const USES = [
    { value: 'subscription', label: 'Claude subscription' },
    { value: 'api_key', label: 'API key' },
  ];

  let secret = $state('');
  let busy = $state(false);
  let error = $state('');
  let showToken = $state(false);

  // Untouched fields follow what is saved.
  let typedSizes = $state<CompactionDraft>({});
  const sizes = $derived(compactionFields(view, typedSizes));
  const sizeError = $derived(tokensError(sizes.compact, LEAST_COMPACT_TOKENS));
  const sizePatch = $derived(compactionPatch(view, typedSizes));

  function saveCompaction(event: SubmitEvent) {
    event.preventDefault();
    if (!sizePatch || sizeError) return;
    void save(sizePatch, 'Compaction saved').then(() => {
      if (!error) typedSizes = {};
    });
  }

  const chip = $derived(claudeChip(view));
  const uses = $derived(view.claude.uses);
  const fromEnv = $derived(uses === 'api_key' && view.anthropic.from_env);
  const stored = $derived(uses === 'api_key' ? view.anthropic.key_set : view.claude.token_set);

  // A key or token typed but not saved is what Test tries.
  const typed = $derived(
    secret.trim() && (uses === 'api_key' || showToken) ? { uses, key: secret.trim() } : undefined
  );
  const typedTest = new TypedTest<ProviderCheck>();
  const typedFound = $derived(typed && typedTest.found(typed));

  function test() {
    if (!typed) return ontest();
    const provider = uses === 'api_key' ? 'anthropic' : 'claude';
    const { key } = typed;
    void typedTest.run(typed, () => aiApi.check({ provider, key }));
  }

  async function save(patch: AssistantPatch, done: string) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      onchange(await aiApi.save(patch));
      secret = '';
      toast.success(done);
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function saveSecret(event: SubmitEvent) {
    event.preventDefault();
    if (!secret.trim()) return;
    if (uses === 'api_key') void save({ anthropic: { key: secret.trim() } }, 'API key saved');
    else void save({ claude: { token: secret.trim() } }, 'Token saved');
  }
</script>

<div class="surface flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">Claude</h3>
    <span class="chip {TONE_CLASS[chip.tone]} whitespace-normal">{chip.label}</span>
  </div>
  <p class="text-meta text-fg-2">
    A cloud model, run through Claude Code{view.claude.version ? ` ${view.claude.version}` : ''}.
    Only the footage you pick is in a project, and what the assistant looks at is sent to Anthropic.
  </p>
  {#if !view.claude.installed}
    <p class="text-meta text-danger-text" role="alert">
      {view.desktop
        ? 'Claude Code was not found. Install it, then test again.'
        : 'Claude Code is not in this install. Mount the one on your computer, or build an image with it.'}
      {#if !view.desktop}
        <a class="underline" href={CLAUDE_DOCS} target="_blank" rel="noreferrer">How</a>
      {/if}
    </p>
  {/if}

  <Segmented
    label="Run Claude with"
    options={USES}
    value={uses}
    onchange={(value) =>
      save(
        { claude: { uses: value as ClaudeAuth } },
        value === 'api_key' ? 'Using the API key' : 'Using the subscription'
      )}
  />

  {#if uses === 'subscription'}
    <ClaudeSignIn {view} {onchange} />
    {#if view.desktop}
      <p class="text-meta text-fg-3">Uses the same sign-in as Claude Code in your terminal.</p>
    {/if}
    <button type="button" class="btn-sm self-start" onclick={() => (showToken = !showToken)}>
      {showToken ? 'Hide the token field' : 'Use a token instead'}
    </button>
  {/if}

  {#if uses === 'api_key' || showToken}
    <form class="flex flex-col gap-2" onsubmit={saveSecret}>
      <div>
        <label class="label" for="{fieldId}-secret">
          {uses === 'api_key' ? 'Anthropic API key' : 'Token from claude setup-token'}
        </label>
        <input
          id="{fieldId}-secret"
          class="input"
          type="password"
          autocomplete="new-password"
          placeholder={stored
            ? 'Saved. Type to replace it.'
            : uses === 'api_key'
              ? 'Paste a key'
              : 'Paste the token'}
          bind:value={secret}
        />
        {#if fromEnv}
          <p class="mt-1 text-meta text-fg-2">
            From the server’s environment (ANTHROPIC_API_KEY). A key saved here is used instead.
          </p>
        {/if}
        {#if uses === 'api_key'}
          <p class="mt-1 text-meta text-fg-3">
            Billed per token by Anthropic, even while signed in.
          </p>
        {:else}
          <p class="mt-1 text-meta text-fg-3">
            Run claude setup-token on any computer signed in to your subscription and paste what it
            prints.
          </p>
        {/if}
      </div>
      <div class="flex flex-wrap justify-end gap-2">
        {#if stored && !fromEnv}
          <button
            type="button"
            class="btn-sm btn-ghost"
            disabled={busy}
            onclick={() =>
              uses === 'api_key'
                ? save({ anthropic: { key: '' } }, 'API key removed')
                : save({ claude: { token: '' } }, 'Token removed')}
          >
            Remove
          </button>
        {/if}
        <button type="submit" class="btn btn-primary" disabled={!secret.trim() || busy}>
          {busy ? 'Saving' : 'Save'}
        </button>
      </div>
    </form>
  {/if}

  <form class="flex flex-col gap-2" onsubmit={saveCompaction}>
    <div>
      <label class="label" for="{fieldId}-compact">Compact sessions at (tokens)</label>
      <input
        id="{fieldId}-compact"
        class="input"
        inputmode="numeric"
        autocomplete="off"
        placeholder="Left to Claude Code"
        value={sizes.compact}
        oninput={(event) => (typedSizes.compact = event.currentTarget.value)}
        aria-invalid={!!sizeError}
      />
      {#if sizeError}
        <p class="mt-1 text-meta text-danger-text">{sizeError}</p>
      {/if}
    </div>
    <label class="flex items-center gap-2 text-control">
      <input
        type="checkbox"
        checked={sizes.haikuAtStep}
        onchange={(event) => (typedSizes.haikuAtStep = event.currentTarget.checked)}
      />
      Compact Haiku 5.5 at 100,000 tokens, where its price per token steps up
    </label>
    <div class="flex justify-end">
      <button type="submit" class="btn btn-primary" disabled={!sizePatch || !!sizeError || busy}>
        Save
      </button>
    </div>
  </form>

  <CheckLine
    check={typed ? typedFound?.result : check}
    error={typedFound?.error}
    busy={testing || typedTest.busy}
    disabled={uses === 'api_key' ? !typed && !view.anthropic.key_set : !view.claude.installed}
    ontest={test}
  />
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
</div>
