<!--
  What lies on the programme's picture for a subject mask, drawn in the project's own pixels and fitted as the video is:
  the file's picture while the subject is picked, the mask as a tint or in black and white, and the marks.
-->
<script lang="ts">
  import { engine } from '#lib/engine/client.js';
  import type { MaskBox, MaskFrame, MaskPrompt } from '#lib/api/generated/types.gen.js';
  import { toCanvas, type Placement, type Point, type Size } from '#lib/masks/geometry.js';
  import { maskPath } from '#lib/masks/shape.js';
  import type { MaskView } from '#lib/masks/work.svelte.js';
  import { LatestImage } from '#lib/player/latestImage.svelte.js';

  let {
    canvas,
    placement,
    view,
    file,
    found,
    followed,
    subject,
    prompt,
    drawing,
    cross,
  }: {
    canvas: Size;
    placement: Placement;
    view: MaskView;
    /** The clip's file and the second shown, while the subject is picked. */
    file: { mediaId: string; time: number } | null;
    found: MaskFrame | null;
    /** The mask video and its second shown, where nothing newer was found. */
    followed: { mediaId: string; time: number } | null;
    subject: number;
    prompt: MaskPrompt;
    /** The box being drawn. */
    drawing: MaskBox | null;
    /** Where the keyboard's cross is, on the canvas. */
    cross: Point | null;
  } = $props();

  const WIDTH = 1280;
  const id = $props.id();

  const picture = new LatestImage();
  const mask = new LatestImage();
  const url = (at: { mediaId: string; time: number } | null) =>
    at && engine.frameUrl(at.mediaId, at.time, WIDTH);
  $effect(() => picture.want(url(file)));
  $effect(() => mask.want(view === 'picture' || found ? null : url(followed)));

  const { x1, y1, x2, y2 } = $derived(placement.shown);
  const transform = $derived(`matrix(${placement.matrix.join(' ')})`);
  const shapes = $derived(
    (view === 'picture' ? [] : (found?.objects ?? [])).flatMap(({ object, seen }) =>
      seen ? [{ object, d: maskPath(seen.mask) }] : []
    )
  );
  const boxes = $derived([prompt.box, drawing].filter((box) => !!box));
  /** Sizes of the marks, so they look alike on every canvas. */
  const unit = $derived(Math.max(canvas.width, canvas.height) / 1000);
</script>

{#snippet frame(shown: LatestImage, name?: string)}
  <image
    href={shown.shown}
    data-mask={name}
    width="1"
    height="1"
    preserveAspectRatio="none"
    onload={() => shown.settled()}
    onerror={() => shown.settled()}
  />
{/snippet}

<svg
  class="pointer-events-none absolute inset-0 size-full"
  viewBox="0 0 {canvas.width} {canvas.height}"
  aria-hidden="true"
>
  <defs>
    <clipPath id="{id}-crop">
      <rect x={x1} y={y1} width={x2 - x1} height={y2 - y1} />
    </clipPath>
    {#if mask.shown && view === 'tint'}
      <mask id="{id}-mask" x="0" y="0" width="1" height="1" maskUnits="userSpaceOnUse">
        {@render frame(mask, 'followed')}
      </mask>
    {/if}
  </defs>
  <!-- Inside, the whole picture of the file is 1 by 1. -->
  <g {transform}>
    <g clip-path="url(#{id}-crop)">
      {#if picture.shown}
        {@render frame(picture)}
      {/if}
      {#if view === 'matte' && (found || mask.shown)}
        <rect data-mask="black" class="fill-black" width="1" height="1" />
        {#if mask.shown}
          {@render frame(mask, 'followed')}
        {/if}
      {:else if mask.shown}
        <rect class="fill-accent/50" width="1" height="1" mask="url(#{id}-mask)" />
      {/if}
      {#each shapes as { object, d } (object)}
        <path
          data-mask="found"
          class={view === 'matte'
            ? 'fill-white'
            : object === subject
              ? 'fill-accent/50'
              : 'fill-warn/50'}
          {d}
        />
      {/each}
    </g>
    {#each boxes as box, i (i)}
      <rect
        class="fill-none stroke-accent"
        x={box.x1}
        y={box.y1}
        width={box.x2 - box.x1}
        height={box.y2 - box.y1}
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
    {/each}
  </g>
  {#each prompt.points ?? [] as point, i (i)}
    {const at = $derived(toCanvas(placement, point))}
    <g transform="translate({at.x} {at.y}) scale({unit})">
      <circle class={point.keep ? 'fill-accent-fill' : 'fill-danger-fill'} r="9" />
      <path
        class="fill-none stroke-white"
        stroke-width="2.5"
        d={point.keep ? 'M-5 0H5M0 -5V5' : 'M-5 0H5'}
      />
    </g>
  {/each}
  {#if cross}
    <g transform="translate({cross.x} {cross.y}) scale({unit})" data-testid="mask-cross">
      <path class="fill-none stroke-black" stroke-width="5" d="M-22 0H-6M6 0H22M0 -22V-6M0 6V22" />
      <path class="fill-none stroke-white" stroke-width="2" d="M-22 0H-6M6 0H22M0 -22V-6M0 6V22" />
    </g>
  {/if}
</svg>
