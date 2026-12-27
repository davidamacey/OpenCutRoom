<!-- What a check of a suite service found: the sentence that says what to do, then each ability with its reason. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import type { ServiceStatus } from './api.js';

  let { status }: { status: ServiceStatus } = $props();

  const tone = { ready: 'text-success-text', partly: 'text-warn-text', off: 'text-fg-2' };
</script>

<div class="flex flex-col gap-1.5 text-meta break-words">
  <p class={tone[status.state]} role="status">{status.message}</p>
  {#if status.abilities.length}
    <details open={status.state === 'partly'}>
      <summary class="cursor-pointer text-fg-2">What works</summary>
      <ul class="mt-1 flex flex-col gap-1">
        {#each status.abilities as ability (ability.name)}
          <li class="flex gap-1.5">
            <Icon name={ability.ready ? 'check' : 'x'} />
            <span class={ability.ready ? '' : 'text-fg-3'}>
              {ability.label}{ability.ready ? '' : `: ${ability.reason ?? 'missing'}`}
              {#if ability.ready}<span class="sr-only">ready</span>{/if}
            </span>
          </li>
        {/each}
      </ul>
      <dl class="mt-1.5 text-fg-3">
        {#if status.version}
          <div class="flex gap-1.5">
            <dt>Version</dt>
            <dd>{status.version}</dd>
          </div>
        {/if}
        {#if status.shared_folder}
          <div class="flex gap-1.5">
            <dt>Shared folder</dt>
            <dd>{status.shared_folder.message}</dd>
          </div>
        {/if}
        {#if status.models.length}
          <div class="flex gap-1.5">
            <dt>Models</dt>
            <dd>{status.models.join(', ')}</dd>
          </div>
        {/if}
      </dl>
    </details>
  {/if}
</div>
