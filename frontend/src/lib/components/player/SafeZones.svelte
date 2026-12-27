<!--
  Guides for phone formats over the programme: the format's frame, what to keep words inside, and the captions that
  leave it. The drawing is in the video's own pixels and fitted as the video is, so it lies on the picture.
-->
<script lang="ts">
  import { clipEnd } from '@scarlet/timeline';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import {
    canvasMeasure,
    captionsOutside,
    guideFrame,
    GUIDES,
    safeRect,
    type Guide,
  } from '#lib/titles/safeZones.js';

  const session = editorSession();
  const measure = canvasMeasure();
  let guide = $state<Guide | ''>('');

  const size = $derived(session.project?.settings);
  const zones = $derived(
    guide && size
      ? {
          frame: guideFrame(guide, size.width, size.height),
          safe: safeRect(guide, size.width, size.height),
        }
      : null
  );
  const outside = $derived(
    zones && size && session.timeline
      ? captionsOutside(session.timeline, zones.safe, size.width, size.height, measure)
      : []
  );
  const showing = $derived(
    outside.filter(
      (o) => o.clip.timelineIn <= session.playhead && session.playhead < clipEnd(o.clip)
    )
  );
  /** Everything outside the format's frame. */
  const cutOff = $derived.by(() => {
    if (!zones || !size) return '';
    const { x, y, width, height } = zones.frame;
    return `M0 0H${size.width}V${size.height}H0Z M${x} ${y}h${width}v${height}h-${width}Z`;
  });
  const warning = $derived(
    `${outside.length === 1 ? '1 caption leaves' : `${outside.length} captions leave`} the ${guide} safe area`
  );
</script>

{#if zones && size}
  <svg
    class="pointer-events-none absolute inset-0 size-full"
    viewBox="0 0 {size.width} {size.height}"
    role="img"
    aria-label="{guide} safe area"
  >
    <!-- What the format cuts off is dimmed. -->
    <path class="fill-black/60" fill-rule="evenodd" d={cutOff} />
    <rect
      data-zone="safe"
      {...zones.safe}
      class="fill-none stroke-accent"
      stroke-width="2"
      stroke-dasharray="8 6"
      vector-effect="non-scaling-stroke"
    />
    {#each showing as { clip, box } (clip.id)}
      <rect
        data-zone="caption"
        {...box}
        class="fill-none stroke-warn"
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
    {/each}
  </svg>
{/if}
<select
  class="select absolute top-2 right-2 w-auto bg-surface-1/90"
  aria-label="Safe zones"
  value={guide}
  onchange={(e) => (guide = e.currentTarget.value as Guide | '')}
>
  <option value="">No safe zones</option>
  {#each GUIDES as option (option)}
    <option value={option}>{option} safe zones</option>
  {/each}
</select>
{#if outside.length}
  <p
    role="status"
    class="pointer-events-none absolute bottom-2 left-2 rounded-control bg-black/75 px-2 py-1 text-meta text-warn-text"
  >
    {warning}
  </p>
{/if}
