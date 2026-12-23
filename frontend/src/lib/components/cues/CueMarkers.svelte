<!--
  Thin ticks under the ruler for the editing cues of the recordings on the timeline, where the clips play them.
  Shown only when turned on in the cue lane, and only for cues already read there or read here once.
-->
<script lang="ts">
  import { formatTimestamp } from '#lib/format.js';
  import { cueStore } from '#lib/cues/cueStore.svelte.js';
  import { filterCues, placeCues } from '#lib/cues/filter.js';
  import { mediaClipsFor } from '#lib/transcript/transcriptMap.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';

  let { controller }: { controller: TimelineController } = $props();

  const timeline = $derived(cueStore.markers ? controller.session.timeline : null);
  const mediaIds = $derived(
    timeline ? [...new Set(mediaClipsFor(timeline).map(({ clip }) => clip.mediaId))] : []
  );

  $effect(() => {
    for (const media of mediaIds) void cueStore.load(controller.session.projectId, media);
  });

  const placed = $derived.by(() => {
    if (!timeline) return [];
    return mediaIds.flatMap((media) => {
      const list = cueStore.byMedia.get(media);
      return list?.state === 'ready'
        ? placeCues(filterCues(list.items, cueStore.filter), timeline, media)
        : [];
    });
  });
</script>

{#each placed as mark, i (i)}
  <button
    type="button"
    class="absolute top-3 z-10 h-1.5 min-w-1 rounded-chip bg-fg-3 opacity-60"
    style:left="{mark.start * controller.pps}px"
    style:width="{Math.max(0, mark.end - mark.start) * controller.pps}px"
    aria-label="Cue {mark.cue.code.replaceAll('_', ' ')} at {formatTimestamp(mark.start)}"
    title="{mark.cue.code.replaceAll('_', ' ')}{mark.cue.score == null
      ? ''
      : `, score ${mark.cue.score.toFixed(2)}`}"
    onclick={() => controller.session.seek(mark.start)}
  ></button>
{/each}
