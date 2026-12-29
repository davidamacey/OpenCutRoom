<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import AboutCard from '#lib/components/settings/AboutCard.svelte';
  import AiSection from '#lib/components/settings/ai/AiSection.svelte';
  import CuesCard from '#lib/components/settings/CuesCard.svelte';
  import FoldersCard from '#lib/components/settings/FoldersCard.svelte';
  import GenModels from '#lib/components/settings/GenModels.svelte';
  import MasksCard from '#lib/components/settings/MasksCard.svelte';
  import SuiteCard from '#lib/components/settings/SuiteCard.svelte';
  import ToolKeysCard from '#lib/components/settings/ToolKeysCard.svelte';
  import { settingsApi, type Settings, type Status } from '#lib/components/settings/api.js';
  import { SUITE_SERVICES } from '#lib/components/settings/forms.js';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';

  let settings = $state<Settings>();
  let status = $state<Status>({});
  let settingsError = $state('');
  /** Bumped when a connection is saved, so what depends on it is read again. */
  let checked = $state(0);

  // Each part loads and fails on its own: one broken service must not hide the form that fixes it.
  function loadSettings() {
    settingsError = '';
    settingsApi
      .settings()
      .then((value) => (settings = value))
      .catch((err: unknown) => (settingsError = errorMessage(err)));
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
  loadStatus();
</script>

<PageShell title="Settings">
  <PageHeader
    title="Settings"
    description="The assistant's models, the suite, where films go, the Open WebUI tools and the licences."
  />

  <section class="mb-8" aria-labelledby="assistant-heading">
    <h2 id="assistant-heading" class="mb-3 text-title font-semibold">AI models</h2>
    <AiSection />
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

    <section class="mb-8 max-w-2xl" aria-labelledby="masks-heading">
      <h2 id="masks-heading" class="mb-3 text-title font-semibold">AI masks</h2>
      <MasksCard settings={current} onsaved={saved} />
    </section>

    <section class="mb-8 max-w-2xl" aria-labelledby="cues-heading">
      <h2 id="cues-heading" class="mb-3 text-title font-semibold">Editing cues</h2>
      <CuesCard settings={current} onsaved={saved} />
    </section>

    <section class="max-w-2xl" aria-labelledby="folders-heading">
      <h2 id="folders-heading" class="mb-3 text-title font-semibold">Exports</h2>
      <FoldersCard settings={current} onsaved={saved} />
    </section>

    <section class="mt-8 max-w-2xl" aria-labelledby="tools-heading">
      <h2 id="tools-heading" class="mb-3 text-title font-semibold">Open WebUI tools</h2>
      <ToolKeysCard />
    </section>
  {:else}
    <Skeleton />
  {/if}

  <section id="about" class="mt-8 max-w-2xl scroll-mt-4" aria-labelledby="about-heading">
    <h2 id="about-heading" class="mb-3 text-title font-semibold">About</h2>
    <AboutCard version={status.version} />
  </section>
</PageShell>
