<!-- The project's media: what each file is, how far its preparation is, and a way to add more. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import type { MediaAsset } from '@scarlet/timeline';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import AddFromLibraryDialog from '#lib/components/suite/AddFromLibraryDialog.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTime, plural } from '#lib/format.js';
  import { MediaLibrary } from '#lib/media/library.svelte.js';
  import { Pulls } from '#lib/media/pulls.svelte.js';
  import { mediaState } from '#lib/media/state.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import ImportDialog from './ImportDialog.svelte';

  const session = editorSession();
  const review = reviewState();
  const timeline = timelineController();
  const library = new MediaLibrary(session.projectId);
  const pulls = new Pulls(() => void library.refresh());
  let adding = $state(false);
  let browsing = $state(false);

  $effect(() => untrack(() => library.start()));
  $effect(() => () => pulls.stop());

  const rows = $derived(
    library.items.map((asset) => {
      const state = mediaState(asset);
      const image =
        asset.kind !== 'audio' && state.kind === 'ready'
          ? engine.frameUrl(asset.id, Math.min(1, (asset.duration ?? 0) / 2), 160)
          : null;
      return { asset, state, image };
    })
  );

  function show(asset: MediaAsset) {
    review.close();
    session.sourceMediaId = session.sourceMediaId === asset.id ? null : asset.id;
  }
</script>

<section aria-label="Media" class="flex flex-col gap-2 p-2">
  <div class="flex items-center justify-between gap-2">
    <h2 class="text-body font-semibold">Media</h2>
    <div class="flex gap-1">
      <button type="button" class="btn-sm btn-ghost" onclick={() => (browsing = true)}>
        <Icon name="library" size={14} /> Library
      </button>
      <button type="button" class="btn-sm" onclick={() => (adding = true)}>
        <Icon name="plus" size={14} /> Add
      </button>
    </div>
  </div>
  {#if library.error}
    <ErrorState message={library.error} onretry={() => library.refresh()} />
  {/if}
  <ul class="flex flex-col gap-1">
    {#each rows as { asset, state, image } (asset.id)}
      <li>
        <button
          type="button"
          class="flex w-full items-center gap-2 rounded-control border p-1 text-left hover:bg-surface-2 {session.sourceMediaId ===
          asset.id
            ? 'border-accent-line bg-accent-soft'
            : 'border-transparent'}"
          aria-pressed={session.sourceMediaId === asset.id}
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
          onclick={() => show(asset)}
        >
          <span
            class="flex aspect-video w-16 shrink-0 items-center justify-center overflow-hidden rounded-chip bg-surface-3"
          >
            {#if image}
              <img src={image} alt="" loading="lazy" class="size-full object-cover" />
            {:else}
              <Icon
                name={asset.kind === 'audio' ? 'audio-lines' : 'square-dashed'}
                class="text-fg-3"
              />
            {/if}
          </span>
          <span class="flex min-w-0 flex-1 flex-col">
            <span class="truncate text-meta">{asset.name}</span>
            {#if state.kind === 'ready'}
              <span class="text-caption text-fg-3 tabular-nums">
                {asset.duration ? formatTime(asset.duration) : asset.kind}
              </span>
            {:else}
              <span
                class="truncate text-caption {state.kind === 'failed'
                  ? 'text-danger-text'
                  : 'text-fg-2'}"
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
      </li>
    {/each}
    {#each library.pending as name, i (i)}
      <li class="flex items-center gap-2 p-1 text-meta text-fg-2">
        <Icon name="loader-circle" class="animate-spin" />
        <span class="min-w-0 truncate">Adding {name}</span>
      </li>
    {/each}
    {#if pulls.active}
      <li class="flex items-center gap-2 p-1 text-meta text-fg-2" role="status">
        <Icon name="loader-circle" class="animate-spin" />
        Adding from the library
      </li>
    {/if}
  </ul>
  {#if library.loaded && !library.items.length && !library.pending.length}
    <p class="text-meta text-fg-3">No media yet. Add footage from the server or upload it.</p>
  {:else if library.items.length}
    <p class="text-caption text-fg-3">{plural(library.items.length, 'file')}</p>
  {/if}
</section>

{#if adding}
  <ImportDialog {library} onclose={() => (adding = false)} />
{/if}
{#if browsing}
  <AddFromLibraryDialog
    projectId={session.projectId}
    onclose={() => (browsing = false)}
    onqueued={(job) => void pulls.follow(job)}
  />
{/if}
