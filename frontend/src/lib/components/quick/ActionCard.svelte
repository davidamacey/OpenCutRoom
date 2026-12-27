<!-- One quick action: what it does, a button that runs it as set, and its options. -->
<script lang="ts">
  import { chosen, type OptionSpec, type QuickAction, type Values } from '#lib/quick/actions.js';
  import Icon from '#lib/components/ui/Icon.svelte';

  let {
    action,
    options,
    values,
    blocked,
    state,
    disabled,
    onchange,
    onrun,
  }: {
    action: QuickAction;
    options: OptionSpec[];
    values: Values;
    /** Why it can't run in this project. */
    blocked: string | undefined;
    /** `sending` while the request goes out, `running` while its run is at work. */
    state: 'idle' | 'sending' | 'running';
    disabled: boolean;
    onchange: (key: string, value: string) => void;
    onrun: () => void;
  } = $props();

  const WORDS = { idle: 'Run', sending: 'Sending', running: 'Running' };
</script>

<li class="surface flex min-w-0 flex-col gap-1 p-2">
  <div class="flex items-center gap-2">
    <Icon name={action.icon} size={16} class="text-fg-3" />
    <div class="min-w-0 flex-1">
      <h3 class="text-control font-semibold">{action.label}</h3>
      <p class="text-meta text-fg-2">{action.hint}</p>
    </div>
    <button
      type="button"
      class="btn-sm"
      aria-label="Run {action.label}"
      disabled={disabled || !!blocked || state !== 'idle'}
      onclick={onrun}
    >
      {WORDS[state]}
    </button>
  </div>
  {#if blocked}<p class="text-meta text-fg-3">{blocked}</p>{/if}
  <details>
    <summary class="cursor-pointer text-meta text-fg-3">Options</summary>
    <div class="mt-1 flex flex-col gap-2">
      {#each options as spec (spec.key)}
        <label>
          <span class="label">{spec.label}</span>
          <select
            class="select"
            aria-label={spec.label}
            value={chosen(spec, values).value}
            onchange={(e) => onchange(spec.key, e.currentTarget.value)}
          >
            {#each spec.choices as choice (choice.value)}
              <option value={choice.value}>{choice.label}</option>
            {/each}
          </select>
        </label>
      {/each}
      {#if action.words}
        <label>
          <span class="label">{action.words.label}</span>
          {#if action.words.multiline}
            <textarea
              class="input"
              rows="8"
              maxlength="20000"
              value={values[action.words.key] ?? ''}
              aria-label={action.words.label}
              oninput={(e) => onchange(action.words!.key, e.currentTarget.value)}></textarea>
          {:else}
            <input
              class="input"
              type="text"
              maxlength="200"
              value={values[action.words.key] ?? ''}
              oninput={(e) => onchange(action.words!.key, e.currentTarget.value)}
            />
          {/if}
        </label>
      {/if}
    </div>
  </details>
</li>
