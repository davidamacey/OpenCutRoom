<!--
  The model new requests use when nobody picks one. Automatic follows the privacy rule on the server: a local model
  when one is set, a cloud model only when nothing local is. A pick of the owner's own always wins.
-->
<script lang="ts">
  import { toast } from '#lib/stores/toast.svelte.js';
  import { errorMessage } from '#lib/api/http.js';
  import { aiApi, type AssistantView, type ProviderCheck, type ProviderId } from './api.js';
  import { choiceKey, defaultReasonText, parseChoiceKey } from './forms.js';
  import { agentLabel, choiceLabel } from './labels.js';

  let {
    view,
    checks,
    syncError,
    onchange,
  }: {
    view: AssistantView;
    checks: Partial<Record<ProviderId, ProviderCheck>>;
    syncError: string;
    onchange: (view: AssistantView) => void;
  } = $props();

  const fieldId = $props.id();
  const PROVIDER_OF: Partial<Record<string, ProviderId>> = {
    lmstudio: 'local',
    ollama: 'ollama',
    openrouter: 'openrouter',
    custom: 'custom',
  };

  let busy = $state(false);
  let error = $state('');

  const current = $derived(view.default_model);
  // Each agent that is ready, then each model its last test listed.
  const groups = $derived(
    current.options.map((option) => {
      const provider = PROVIDER_OF[option.agent];
      const listed = (provider ? checks[provider]?.models : undefined) ?? [];
      // The owner's pick is offered before any test has listed it, or the box would show nothing.
      const picked =
        current.owner_choice?.agent === option.agent ? current.owner_choice.model : null;
      const ids = [
        ...new Set([option.model, picked, ...listed.map((m) => m.id)].filter((id) => !!id)),
      ];
      return {
        agent: option.agent,
        local: option.local,
        values: [
          { key: option.agent, label: `${agentLabel(option.agent)}, its own default` },
          ...ids.map((id) => ({ key: `${option.agent}:${id}`, label: id as string })),
        ],
      };
    })
  );
  const selected = $derived(choiceKey(current.owner_choice));

  async function pick(key: string) {
    if (busy || key === selected) return;
    busy = true;
    error = '';
    try {
      onchange(await aiApi.save({ default_model: parseChoiceKey(key) }));
      toast.success('Default model saved');
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="surface flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">Default model</h3>
    {#if current.choice}
      <span class="chip {current.local ? 'chip-accent' : 'chip-warn'}">
        {current.local ? 'Local' : 'Cloud'}
      </span>
    {/if}
  </div>
  <p class="text-control">
    {current.choice ? choiceLabel(current.choice) : 'None yet'}
  </p>
  <p class="text-meta text-fg-2">{defaultReasonText(view)}</p>

  <div>
    <label class="label" for="{fieldId}-pick">New requests use</label>
    <select
      id="{fieldId}-pick"
      class="select"
      disabled={busy}
      value={selected}
      onchange={(event) => pick(event.currentTarget.value)}
    >
      <option value="">Automatic, local first</option>
      {#each groups as group (group.agent)}
        <optgroup label="{agentLabel(group.agent)} ({group.local ? 'local' : 'cloud'})">
          {#each group.values as value (value.key)}
            <option value={value.key}>{value.label}</option>
          {/each}
        </optgroup>
      {/each}
    </select>
    <p class="mt-1 text-meta text-fg-3">
      A project keeps the model it was started with; change it in the project's chat.
    </p>
  </div>

  {#if syncError}
    <p class="text-meta break-words text-danger-text" role="alert">
      The editor's own default could not be updated: {syncError}
    </p>
  {/if}
  {#if error}
    <p class="text-meta break-words text-danger-text" role="alert">{error}</p>
  {/if}
</div>
