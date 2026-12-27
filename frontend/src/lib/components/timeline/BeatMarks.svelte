<!-- The beats of the music, as ticks under the ruler where the timeline plays them; a bar's first beat is taller. -->
<script lang="ts">
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';

  let { controller }: { controller: TimelineController } = $props();

  const shown = $derived(
    controller.beats.filter(
      (b) => b.time >= controller.visible.start && b.time <= controller.visible.end
    )
  );
</script>

{#each shown as beat, i (i)}
  <span
    data-testid="beat"
    data-downbeat={beat.bar_position === 1 || undefined}
    class="pointer-events-none absolute top-6 z-10 w-px bg-accent {beat.bar_position === 1
      ? 'h-3'
      : 'h-1.5'}"
    style:left="{beat.time * controller.pps}px"
  ></span>
{/each}
