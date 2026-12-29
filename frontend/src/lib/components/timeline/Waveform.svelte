<!-- The sound of a media clip, drawn a tile at a time over the part of the clip in view. -->
<script lang="ts">
  import type { MediaClip } from '@scarlet/timeline';
  import { waveformTiles } from '#lib/timeline/view.js';
  import type { WaveformLoader } from '#lib/timeline/waveforms.js';
  import WaveTile from './WaveTile.svelte';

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
    loader: Pick<WaveformLoader, 'load'>;
  } = $props();

  const COLUMNS = 256;
  const tiles = $derived(
    waveformTiles(clip, pps, from, to)
      .filter((t) => t.from < (duration ?? Infinity))
      .map((tile) => {
        const end = Math.min(tile.to, duration ?? tile.to);
        const columns = Math.max(
          1,
          Math.round((COLUMNS * (end - tile.from)) / (tile.to - tile.from))
        );
        return { ...tile, end, columns };
      })
  );
</script>

{#each tiles as tile (`${tile.from}:${tile.to}`)}
  <WaveTile
    mediaId={clip.mediaId}
    from={tile.from}
    to={tile.end}
    columns={tile.columns}
    audioTrack={clip.audioTrack}
    x={tile.x}
    width={tile.width}
    reverse={clip.reverse}
    {loader}
  />
{/each}
