<!--
  The settings page's AI section: the default model, Claude, the other providers and the programs found. Each part
  saves on its own; every save restarts the assistant so it sees the change.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import ClaudeCard from './ClaudeCard.svelte';
  import ClisCard from './ClisCard.svelte';
  import DefaultModelCard from './DefaultModelCard.svelte';
  import ProviderCard from './ProviderCard.svelte';
  import {
    aiApi,
    type AgentId,
    type AssistantView,
    type ProviderCheck,
    type ProviderId,
  } from './api.js';
  import { PROVIDER_CARDS, configured } from './forms.js';
  import { engineError } from '#lib/engine/client.js';
  import { syncEngineDefault } from './engineDefault.js';

  let view = $state<AssistantView>();
  let loadError = $state('');
  let refreshing = $state(false);
  let checks = $state<Partial<Record<ProviderId, ProviderCheck>>>({});
  let testing = $state<Partial<Record<ProviderId, boolean>>>({});
  let syncError = $state('');
  let synced: AgentId | undefined;

  async function load(refresh = false) {
    loadError = '';
    refreshing = refresh;
    try {
      view = await aiApi.assistant(refresh);
    } catch (err) {
      loadError = errorMessage(err);
    } finally {
      refreshing = false;
    }
  }

  async function test(provider: ProviderId) {
    if (testing[provider]) return;
    testing[provider] = true;
    try {
      checks[provider] = await aiApi.check({ provider });
    } catch (err) {
      checks[provider] = {
        provider,
        configured: true,
        reachable: false,
        signed_in: null,
        models: [],
        message: errorMessage(err),
      };
    } finally {
      testing[provider] = false;
    }
  }

  // The engine's own default follows the chosen one, whenever it changes.
  $effect(() => {
    const agent = view?.default_model.choice?.agent;
    if (!agent || agent === synced) return;
    synced = agent;
    syncError = '';
    syncEngineDefault(agent).catch((err: unknown) => {
      synced = undefined;
      syncError = engineError(err);
    });
  });

  onMount(() => {
    void (async () => {
      await load();
      if (!view) return;
      // Test what is set up, so each card says at once whether it answers.
      const ready = view;
      for (const card of PROVIDER_CARDS) if (configured(ready, card.id)) void test(card.id);
    })();
  });

  const claudeTest = $derived<ProviderId>(view?.claude.uses === 'api_key' ? 'anthropic' : 'claude');
  const set = (next: AssistantView) => (view = next);
</script>

{#if loadError}
  <ErrorState message={loadError} onretry={() => load()} />
{:else if view}
  {const current = $derived(view)}
  <div class="card-grid items-start">
    <DefaultModelCard view={current} {checks} {syncError} onchange={set} />
    <ClaudeCard
      view={current}
      check={checks[claudeTest]}
      testing={!!testing[claudeTest]}
      onchange={set}
      ontest={() => test(claudeTest)}
    />
    {#each PROVIDER_CARDS as spec (spec.id)}
      <ProviderCard
        {spec}
        view={current}
        check={checks[spec.id]}
        testing={!!testing[spec.id]}
        onchange={set}
        ontest={() => test(spec.id)}
      />
    {/each}
    <ClisCard view={current} busy={refreshing} onrefresh={() => load(true)} />
  </div>
{:else}
  <Skeleton />
{/if}
