<!-- The agent programs found on this computer. Ollama, the local model, OpenRouter and custom endpoints run through Claude Code. -->
<script lang="ts">
  import type { AssistantView } from './api.js';
  import { agentLabel, CLAUDE_DOCS } from './labels.js';

  let { view, onrefresh, busy }: { view: AssistantView; onrefresh: () => void; busy: boolean } =
    $props();
</script>

<div class="surface flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h3 class="text-title font-semibold">Agent programs</h3>
    <button type="button" class="btn-sm" disabled={busy} onclick={onrefresh}>
      {busy ? 'Looking' : 'Look again'}
    </button>
  </div>
  <p class="text-meta text-fg-2">
    {view.desktop
      ? 'Found on your computer. Install one and look again to use it.'
      : 'Claude Code runs every provider above. The published image has none: mount the one on your computer, or build an image with it.'}
    {#if !view.desktop}
      <a class="underline" href={CLAUDE_DOCS} target="_blank" rel="noreferrer">How</a>
    {/if}
  </p>
  <ul class="flex flex-col gap-1.5">
    {#each view.clis as cli (cli.id)}
      <li class="flex flex-wrap items-center justify-between gap-2 text-control">
        <span>{agentLabel(cli.id)}</span>
        <span class="flex flex-wrap items-center gap-1.5">
          {#if cli.bundled}
            <span class="chip">Included</span>
          {/if}
          <span class="chip {cli.installed ? 'chip-success' : ''}">
            {cli.installed ? (cli.version ?? 'Installed') : 'Not found'}
          </span>
        </span>
      </li>
    {/each}
  </ul>
</div>
