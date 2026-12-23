<!-- Which assistant and model the next request goes to, from what the engine's hosts report. -->
<script lang="ts">
  import { agentLabel, type AgentChoice } from '#lib/chat/agentChoices.js';

  let {
    choices,
    selected,
    defaultKey,
    effort,
    onchange,
  }: {
    choices: AgentChoice[];
    selected: AgentChoice | undefined;
    /** The choice the owner's default resolves to, marked in the list. */
    defaultKey?: string;
    effort: string | undefined;
    onchange: (choice: AgentChoice, effort: string | undefined) => void;
  } = $props();

  const groups = $derived(Object.entries(Object.groupBy(choices, (c) => c.agent)));
</script>

<div class="flex flex-wrap gap-2">
  <select
    class="select min-w-0 flex-1"
    aria-label="Model"
    value={selected?.key ?? ''}
    onchange={(e) => {
      const next = choices.find((c) => c.key === e.currentTarget.value);
      if (next) onchange(next, effort);
    }}
  >
    {#if !selected}<option value="" disabled>Choose a model</option>{/if}
    {#each groups as [agent, models] (agent)}
      <optgroup label={agentLabel(models![0].agent)}>
        {#each models! as choice (choice.key)}
          <option value={choice.key}>
            {choice.label}{choice.key === defaultKey ? ' (default)' : ''}
          </option>
        {/each}
      </optgroup>
    {/each}
  </select>
  {#if selected?.efforts.length}
    <select
      class="select w-auto"
      aria-label="Thinking effort"
      value={effort ?? ''}
      onchange={(e) => onchange(selected, e.currentTarget.value || undefined)}
    >
      <option value="">Default effort</option>
      {#each selected.efforts as option (option.id)}
        <option value={option.id}>{option.label ?? option.id}</option>
      {/each}
    </select>
  {/if}
</div>
