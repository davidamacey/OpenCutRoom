<!--
  One tile of a clip's waveform. It fetches and draws when what it shows changes (the file, the stretch of source,
  the column count), not when the tile only moves, so a drag, a save or a scroll does not draw it again.
-->
<script lang="ts">
  import type { WaveformLoader, WaveRequest } from '#lib/timeline/waveforms.js';

  let {
    mediaId,
    from,
    to,
    columns,
    audioTrack,
    x,
    width,
    reverse = false,
    loader,
  }: Omit<WaveRequest, 'points'> & {
    /** Columns drawn: a tile past the end of the file draws only as far as the file goes. */
    columns: number;
    /** Pixels from the clip's left edge. */
    x: number;
    width: number;
    reverse?: boolean;
    loader: Pick<WaveformLoader, 'load'>;
  } = $props();

  const COLUMNS = 256;
  const HEIGHT = 32;
  let canvas = $state<HTMLCanvasElement>();
  // Props from a list item change whenever the item does: the request, compared by value, is what the draw follows.
  const request = $derived.by(() => {
    const value: WaveRequest = { mediaId, from, to, points: columns, audioTrack };
    return JSON.stringify(value);
  });

  $effect(() => {
    const target = canvas;
    if (!target) return;
    let live = true;
    const wanted = JSON.parse(request) as WaveRequest;
    const points = wanted.points;
    loader
      .load(wanted)
      .then((peaks) => {
        const context = live ? target.getContext('2d') : null;
        if (!context) return;
        context.clearRect(0, 0, COLUMNS, HEIGHT);
        context.fillStyle = getComputedStyle(target).color;
        for (let i = 0; i < Math.min(points, peaks.length); i++) {
          const height = Math.max(1, peaks[i] * HEIGHT);
          context.fillRect(i, (HEIGHT - height) / 2, 1, height);
        }
      })
      // Peaks are not there while the engine still prepares them; the next draw asks again.
      .catch(() => target.setAttribute('data-state', 'unavailable'));
    return () => {
      live = false;
    };
  });
</script>

<canvas
  bind:this={canvas}
  width={COLUMNS}
  height={HEIGHT}
  class={[
    'pointer-events-none absolute bottom-0 h-1/2 text-success-text opacity-80',
    reverse && '-scale-x-100',
  ]}
  style:left="{x}px"
  style:width="{width}px"
  aria-hidden="true"
></canvas>
