<!-- The sound of a media clip, drawn a tile at a time over the part of the clip in view. -->
<script lang="ts">
  import type { MediaClip } from '@scarlet/timeline';
  import { waveformTiles, type WaveTile } from '#lib/timeline/view.js';
  import type { WaveformLoader } from '#lib/timeline/waveforms.js';

  let {
    clip,
    duration,
    pps,
    from,
    to,
    loader,
  }: {
    clip: MediaClip;
    /** Length of the source file, when known. */
    duration: number | undefined;
    pps: number;
    /** The timeline times drawn. */
    from: number;
    to: number;
    loader: WaveformLoader;
  } = $props();

  const COLUMNS = 256;
  const HEIGHT = 32;
  const tiles = $derived(
    waveformTiles(clip, pps, from, to).filter((t) => t.from < (duration ?? Infinity))
  );

  function draw(tile: WaveTile) {
    return (canvas: HTMLCanvasElement) => {
      let live = true;
      const end = Math.min(tile.to, duration ?? tile.to);
      // A tile past the end of the file is drawn only as far as the file goes.
      const columns = Math.max(
        1,
        Math.round((COLUMNS * (end - tile.from)) / (tile.to - tile.from))
      );
      loader
        .load({
          mediaId: clip.mediaId,
          from: tile.from,
          to: end,
          points: columns,
          audioTrack: clip.audioTrack,
        })
        .then((peaks) => {
          const context = live ? canvas.getContext('2d') : null;
          if (!context) return;
          context.clearRect(0, 0, COLUMNS, HEIGHT);
          context.fillStyle = getComputedStyle(canvas).color;
          for (let x = 0; x < Math.min(columns, peaks.length); x++) {
            const height = Math.max(1, peaks[x] * HEIGHT);
            context.fillRect(x, (HEIGHT - height) / 2, 1, height);
          }
        })
        // Peaks are not there while the engine still prepares them; the next draw asks again.
        .catch(() => canvas.setAttribute('data-state', 'unavailable'));
      return () => {
        live = false;
      };
    };
  }
</script>

{#each tiles as tile (`${tile.from}:${tile.to}`)}
  <canvas
    width={COLUMNS}
    height={HEIGHT}
    class={[
      'pointer-events-none absolute bottom-0 h-1/2 text-success-text opacity-80',
      clip.reverse && '-scale-x-100',
    ]}
    style:left="{tile.x}px"
    style:width="{tile.width}px"
    aria-hidden="true"
    {@attach draw(tile)}
  ></canvas>
{/each}
