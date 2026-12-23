<!-- The markers along the ruler; pressing one moves the playhead to it. -->
<script lang="ts">
  import { formatTimestamp } from '#lib/format.js';
  import { MARKER_LABELS } from '#lib/timeline/markers.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';

  let { controller }: { controller: TimelineController } = $props();
</script>

{#each controller.shown?.markers ?? [] as marker (marker.id)}
  <button
    type="button"
    data-marker={marker.id}
    class={[
      'absolute top-0 z-10 h-3 w-2 -translate-x-1/2 rounded-chip',
      marker.kind === 'chapter' ? 'bg-accent' : 'bg-warn',
    ]}
    style:left="{marker.time * controller.pps}px"
    aria-label="{MARKER_LABELS[marker.kind]} marker at {formatTimestamp(
      marker.time
    )}: {marker.text}"
    title={marker.text || marker.kind}
    onclick={() => controller.session.seek(marker.time)}
  ></button>
{/each}
