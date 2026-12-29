<!-- One file of the bin: press to open it in the source monitor, drag it onto a track. -->
<script lang="ts">
  import type { MediaAsset } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTime } from '#lib/format.js';
  import { is360 } from '#lib/inspector/sphere.js';
  import { mediaState } from '#lib/media/state.js';
  import { reviewState } from '#lib/review/review.svelte.js';

  let { asset, ondetails }: { asset: MediaAsset; ondetails: () => void } = $props();

  const session = editorSession();
  const review = reviewState();
  const timeline = timelineController();

  const state = $derived(mediaState(asset));
  const image = $derived(
    asset.kind !== 'audio' && state.kind === 'ready'
      ? engine.frameUrl(asset.id, Math.min(1, (asset.duration ?? 0) / 2), 160)
      : null
  );
  const shown = $derived(session.sourceMediaId === asset.id);

  function show() {
    review.close();
    session.sourceMediaId = shown ? null : asset.id;
  }
</script>

<li class="flex items-center gap-1">
  <button
    type="button"
    class="flex min-w-0 flex-1 items-center gap-2 rounded-control border p-1 text-left hover:bg-surface-2 {shown
      ? 'border-accent-line bg-accent-soft'
      : 'border-transparent'}"
    aria-pressed={shown}
    title={state.kind === 'ready'
      ? 'Open in the source monitor, or drag onto a track (hold Ctrl to insert)'
      : undefined}
    draggable={state.kind === 'ready'}
    ondragstart={(e) => {
      // The drop reads the file from the timeline's state; the text is for browsers that need some.
      e.dataTransfer?.setData('text/plain', asset.name);
      if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy';
      timeline.beginMediaDrag(asset.id);
    }}
    ondragend={() => timeline.endMediaDrag()}
    onclick={show}
  >
    <span
      class="flex aspect-video w-16 shrink-0 items-center justify-center overflow-hidden rounded-chip bg-surface-3"
    >
      {#if image}
        <img src={image} alt="" loading="lazy" class="size-full object-cover" />
      {:else}
        <Icon name={asset.kind === 'audio' ? 'audio-lines' : 'square-dashed'} class="text-fg-3" />
      {/if}
    </span>
    <span class="flex min-w-0 flex-1 flex-col">
      <span class="truncate text-meta">{asset.name}</span>
      {#if state.kind === 'ready'}
        <span class="text-caption text-fg-3 tabular-nums">
          {asset.duration ? formatTime(asset.duration) : asset.kind}{is360(asset) ? ' · 360°' : ''}
        </span>
      {:else}
        <span
          class="truncate text-caption {state.kind === 'failed' ? 'text-danger-text' : 'text-fg-2'}"
        >
          {state.label}
        </span>
        {#if state.kind === 'processing'}
          <progress
            class="progress"
            max="1"
            value={state.fraction}
            aria-label="{state.label}: {asset.name}"
          ></progress>
        {/if}
      {/if}
    </span>
  </button>
  <!-- The engine organises only the editor's own footage and sound. -->
  {#if asset.kind !== 'graphic' && asset.status !== 'failed'}
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Details of {asset.name}"
      title="Details"
      onclick={ondetails}
    >
      <Icon name="settings" size={14} />
    </button>
  {/if}
</li>
