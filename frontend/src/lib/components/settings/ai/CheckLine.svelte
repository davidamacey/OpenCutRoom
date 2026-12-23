<!-- The test button of a provider and what its last test found. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { ProviderCheck } from './api.js';
  import { modelSummary } from './forms.js';

  let {
    check,
    busy,
    disabled = false,
    ontest,
  }: {
    check: ProviderCheck | undefined;
    busy: boolean;
    disabled?: boolean;
    ontest: () => void;
  } = $props();

  const summary = $derived(modelSummary(check));
</script>

<div class="flex flex-wrap items-center gap-2">
  <button type="button" class="btn-sm" disabled={disabled || busy} onclick={ontest}>
    <Icon name={busy ? 'loader-circle' : 'refresh-cw'} />
    {busy ? 'Testing' : 'Test'}
  </button>
  {#if check?.message}
    <span class="text-meta break-words text-fg-2" role="status">{check.message}</span>
  {:else if summary}
    <span class="text-meta break-words text-fg-2" role="status">{summary}</span>
  {/if}
</div>
