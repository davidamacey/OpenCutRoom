<!-- Pictures from the source along a video clip, only for the part in view. -->
<script lang="ts">
  import type { MediaClip } from '@scarlet/timeline';
  import { thumbnailSlots } from '#lib/timeline/view.js';

  let {
    clip,
    pps,
    from,
    to,
    frameUrl,
  }: {
    clip: MediaClip;
    pps: number;
    from: number;
    to: number;
    /** Null where there is no picture. */
    frameUrl: (mediaId: string, time: number, width: number) => string | null;
  } = $props();

  const WIDTH = 96;
  const slots = $derived(
    thumbnailSlots(clip, pps, from, to, WIDTH).flatMap(({ x, time }) => {
      const src = frameUrl(clip.mediaId, time, WIDTH * 2);
      return src ? [{ x, src }] : [];
    })
  );
</script>

{#each slots as slot (slot.x)}
  <img
    src={slot.src}
    alt=""
    loading="lazy"
    decoding="async"
    draggable="false"
    class="pointer-events-none absolute inset-y-0 h-full object-cover opacity-60"
    style:left="{slot.x}px"
    style:width="{WIDTH}px"
  />
{/each}
