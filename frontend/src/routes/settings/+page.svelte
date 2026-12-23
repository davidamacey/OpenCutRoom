<script lang="ts">
  import ClaudeCard from '#lib/components/settings/ClaudeCard.svelte';
  import FoldersCard from '#lib/components/settings/FoldersCard.svelte';
  import GenModels from '#lib/components/settings/GenModels.svelte';
  import LocalModelCard from '#lib/components/settings/LocalModelCard.svelte';
  import SuiteCard from '#lib/components/settings/SuiteCard.svelte';
  import {
    errorText,
    settingsApi,
    type Assistant,
    type Settings,
    type Status,
  } from '#lib/components/settings/api.js';
  import { SUITE_SERVICES } from '#lib/components/settings/forms.js';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';

  let settings = $state<Settings>();
  let assistant = $state<Assistant>();
  let status = $state<Status>({});
  let settingsError = $state('');
  let assistantError = $state('');
  /** Bumped when a connection is saved, so what depends on it is read again. */
  let checked = $state(0);

  // Each part loads and fails on its own: one broken service must not hide the form that fixes it.
  function loadSettings() {
    settingsError = '';
    settingsApi
      .settings()
      .then((value) => (settings = value))
      .catch((err: unknown) => (settingsError = errorText(err)));
  }
  function loadAssistant() {
    assistantError = '';
    settingsApi
      .assistant()
      .then((value) => (assistant = value))
      .catch((err: unknown) => (assistantError = errorText(err)));
  }
  function loadStatus() {
    settingsApi
      .status()
      .then((value) => (status = value))
      // Without a status each service shows as not checked.
      .catch(() => (status = {}));
  }

  function saved(value: Settings) {
    settings = value;
    checked += 1;
    loadStatus();
  }

  loadSettings();
  loadAssistant();
  loadStatus();
</script>

<PageShell title="Settings">
  <PageHeader title="Settings" description="The assistant, the suite and where films go." />

  <section class="mb-8" aria-labelledby="assistant-heading">
    <h2 id="assistant-heading" class="mb-3 text-title font-semibold">Assistant</h2>
    {#if assistantError}
      <ErrorState message={assistantError} onretry={loadAssistant} />
    {:else if assistant}
      <div class="card-grid items-start">
        <ClaudeCard {assistant} onchange={(value) => (assistant = value)} />
        <LocalModelCard {assistant} onchange={(value) => (assistant = value)} />
      </div>
    {:else}
      <Skeleton />
    {/if}
  </section>

  {#if settingsError}
    <ErrorState message={settingsError} onretry={loadSettings} />
  {:else if settings}
    {const current = $derived(settings)}
    <section class="mb-8" aria-labelledby="suite-heading">
      <h2 id="suite-heading" class="mb-3 text-title font-semibold">Suite connections</h2>
      <div class="card-grid items-start">
        {#each SUITE_SERVICES as service (service.id)}
          <SuiteCard
            {...service}
            settings={current}
            status={status.suite?.[service.id]}
            onsaved={saved}
          >
            {#if service.id === 'hearth'}
              {#key checked}
                <GenModels />
              {/key}
            {/if}
          </SuiteCard>
        {/each}
      </div>
    </section>

    <section class="max-w-2xl" aria-labelledby="folders-heading">
      <h2 id="folders-heading" class="mb-3 text-title font-semibold">Exports</h2>
      <FoldersCard settings={current} onsaved={saved} />
    </section>
  {:else}
    <Skeleton />
  {/if}
</PageShell>
