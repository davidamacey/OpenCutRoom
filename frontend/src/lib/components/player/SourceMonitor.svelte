<!-- One source file over the programme monitor, played from the engine's preview copy. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';

  let { mediaId }: { mediaId: string } = $props();

  const session = editorSession();
  const asset = $derived(session.project?.media.find((m) => m.id === mediaId));
  /** The preview copy that failed to load, when the original is tried instead. */
  let noProxy = $state<string | null>(null);
  const src = $derived(
    engine.mediaFileUrl(mediaId, asset?.kind !== 'image' && noProxy !== mediaId)
  );
  let element = $state<HTMLMediaElement | null>(null);

  // A new file starts at its beginning; the transcript and the marks seek this element through the session.
  $effect(() => {
    void mediaId;
    session.source.time = 0;
  });
  $effect(() => {
    const media = element;
    if (!media) return;
    return session.source.onSeek((time) => (media.currentTime = time));
  });
</script>

<div class="absolute inset-0 bg-black">
  {#if asset?.kind === 'image'}
    <img {src} alt={asset.name} class="size-full object-contain" />
  {:else if asset?.kind === 'audio'}
    <div class="flex size-full items-center justify-center p-4">
      <audio
        {src}
        controls
        class="w-full max-w-md"
        bind:this={element}
        ontimeupdate={(e) => (session.source.time = e.currentTarget.currentTime)}
        onerror={() => (noProxy = mediaId)}
      ></audio>
    </div>
  {:else}
    <!-- Source footage has no caption file; its words are in the transcript panel. -->
    <video
      {src}
      controls
      playsinline
      class="size-full object-contain"
      bind:this={element}
      ontimeupdate={(e) => (session.source.time = e.currentTarget.currentTime)}
      onerror={() => (noProxy = mediaId)}
    >
      <track kind="captions" />
    </video>
  {/if}
  <div class="absolute top-2 left-2 flex max-w-[calc(100%-1rem)] items-center gap-2">
    <span class="chip min-w-0"><span class="truncate">{asset?.name ?? 'Source'}</span></span>
    <button
      type="button"
      class="btn-sm btn-icon"
      aria-label="Close the source monitor"
      onclick={() => (session.sourceMediaId = null)}
    >
      <Icon name="x" />
    </button>
  </div>
</div>
