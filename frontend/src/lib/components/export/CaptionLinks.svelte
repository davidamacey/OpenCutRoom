<!-- Each caption track as SRT or VTT, cut to the range chosen for the video. -->
<script lang="ts">
  import {
    captionExportHasCues,
    captionTracks,
    type TimeRange,
    type Timeline,
  } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine } from '#lib/engine/client.js';
  import { formatTimestamp } from '#lib/format.js';
  import { frameRange } from './options.js';

  let {
    projectId,
    version,
    timeline,
    fps,
    duration,
    from,
    to,
  }: {
    projectId: string;
    version: string;
    timeline: Timeline;
    fps: number;
    /** Seconds. */
    duration: number;
    from: string;
    to: string;
  } = $props();

  const tracks = $derived(captionTracks(timeline).map(({ track }) => track));
  const chosen = $derived(frameRange({ from, to }, fps, duration));
  const range: TimeRange | undefined = $derived(typeof chosen === 'object' ? chosen : undefined);
  const options = (trackId: string) => ({ trackId, ...range });
</script>

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="captions-title">
  <h2 id="captions-title" class="text-title font-semibold">Captions</h2>
  {#if typeof chosen === 'string'}
    <p class="text-meta text-danger-text" role="alert">{chosen}</p>
  {:else}
    {#if range}
      <p class="text-meta text-fg-2">
        {formatTimestamp(range.start)} to {formatTimestamp(range.end)}, the range set under
        Advanced, with times counted from its start.
      </p>
    {/if}
    {#each tracks as track (track.id)}
      <div class="flex flex-wrap items-center gap-2">
        <span class="min-w-0 flex-1 text-body break-words">{track.name}</span>
        {#if !captionExportHasCues(timeline, { trackId: track.id, range })}
          <span class="text-meta text-fg-2">No captions in this range.</span>
        {:else}
          <a class="btn-sm" href={engine.srtUrl(projectId, version, options(track.id))} download>
            <Icon name="download" size={14} /> SRT
          </a>
          <a class="btn-sm" href={engine.vttUrl(projectId, version, options(track.id))} download>
            <Icon name="download" size={14} /> VTT
          </a>
        {/if}
      </div>
    {:else}
      <p class="text-body text-fg-2">This cut has no captions.</p>
    {/each}
  {/if}
</section>
