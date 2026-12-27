<!--
  Two frames side by side over the player while an edit is trimmed. Each side loads one frame at a time, newest wanted
  first, so no more than two are ever asked of the engine at once.
-->
<script lang="ts">
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { LatestImage } from '#lib/player/latestImage.svelte.js';
  import { trimFrames } from '#lib/timeline/trimView.js';

  const session = editorSession();
  const controller = timelineController();
  const WIDTH = 640;

  const view = $derived.by(() => {
    const { base, gesture, preview } = controller;
    const fps = session.project?.settings.fps;
    if (!base || !gesture || !fps) return null;
    return trimFrames(base, preview ?? base, gesture, fps);
  });

  const images = [new LatestImage(), new LatestImage()];
  $effect(() => {
    images.forEach((image, i) => {
      const picture = view?.sides[i].picture;
      image.want(
        picture?.kind === 'media' ? engine.frameUrl(picture.mediaId, picture.time, WIDTH) : null
      );
    });
  });
</script>

{#if view}
  <div
    data-testid="trim-view"
    class="pointer-events-none absolute inset-0 grid grid-cols-2 gap-px bg-line"
  >
    {#each view.sides as side, i (i)}
      <figure class="relative min-h-0 min-w-0 bg-black">
        {#if side.picture?.kind === 'color'}
          <div class="absolute inset-0" style:background-color={side.picture.color}></div>
        {:else if side.picture && images[i].shown}
          <img
            src={images[i].shown}
            onload={() => images[i].settled()}
            onerror={() => images[i].settled()}
            alt={side.label}
            class="absolute inset-0 size-full object-contain"
          />
        {/if}
        <figcaption
          class="absolute bottom-1 left-1 rounded-chip bg-black/75 px-1 text-caption text-fg-1"
        >
          {side.label}{side.picture ? '' : ': no clip'}
        </figcaption>
      </figure>
    {/each}
  </div>
{/if}
