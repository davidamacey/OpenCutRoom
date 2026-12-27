<!-- What has been generated into this project. The prompt is model input, shown as plain text. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTime } from '#lib/format.js';
  import { GeneratedAssets } from '#lib/gen/assets.svelte.js';

  const session = editorSession();
  const assets = new GeneratedAssets(session.projectId);

  $effect(() => untrack(() => assets.start()));
</script>

<section aria-label="Generated files" class="flex flex-col gap-2">
  <h2 class="text-title font-semibold">Generated files</h2>
  {#if assets.error}
    <ErrorState message={assets.error} onretry={() => assets.refresh()} />
  {/if}
  {#if assets.items.length === 0 && !assets.error}
    <p class="text-body text-fg-2">Files appear here and in the media bin.</p>
  {/if}
  <ul class="card-grid">
    {#each assets.items as asset (asset.id)}
      <li class="surface flex flex-col gap-1 p-2">
        {#if asset.status === 'failed'}
          <p class="text-meta text-danger-text">{asset.error ?? 'The file could not be read.'}</p>
        {:else if asset.kind === 'audio'}
          <audio
            controls
            preload="none"
            class="w-full"
            aria-label={asset.name}
            src={engine.mediaFileUrl(asset.id)}
          ></audio>
        {:else}
          <img
            src={engine.frameUrl(asset.id, 0, 320)}
            alt=""
            loading="lazy"
            class="aspect-video w-full rounded-control bg-black object-contain"
          />
        {/if}
        <p class="truncate text-control" title={asset.name}>{asset.name}</p>
        <p class="line-clamp-3 text-meta text-fg-2">{asset.provenance?.prompt ?? ''}</p>
        <p class="text-meta text-fg-3">
          {asset.provenance?.model ?? ''}
          {asset.duration ? formatTime(asset.duration) : ''}
        </p>
      </li>
    {/each}
  </ul>
</section>
