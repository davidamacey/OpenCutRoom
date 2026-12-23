<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine } from '#lib/engine/client.js';

  let {
    projectId,
    version,
    tracks,
  }: { projectId: string; version: string; tracks: { id: string; name: string }[] } = $props();
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="captions-title">
  <h2 id="captions-title" class="text-title font-semibold">Captions</h2>
  {#each tracks as track (track.id)}
    <div class="flex flex-wrap items-center gap-2">
      <span class="min-w-0 flex-1 text-body break-words">{track.name}</span>
      <a class="btn-sm" href={engine.srtUrl(projectId, version, { trackId: track.id })} download>
        <Icon name="download" size={14} /> SRT
      </a>
      <a class="btn-sm" href={engine.vttUrl(projectId, version, { trackId: track.id })} download>
        <Icon name="download" size={14} /> VTT
      </a>
    </div>
  {:else}
    <p class="text-body text-fg-2">This cut has no captions.</p>
  {/each}
</section>
