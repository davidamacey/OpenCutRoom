<!-- One clip: its picture or sound, its name and the two trim handles. -->
<script lang="ts">
  import { clipDuration, type Clip, type TrackKind } from '@scarlet/timeline';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import type { Zone } from '#lib/timeline/drag.js';
  import type { WaveformLoader } from '#lib/timeline/waveforms.js';
  import Filmstrip from './Filmstrip.svelte';
  import Waveform from './Waveform.svelte';

  let {
    clip,
    kind,
    laneId,
    controller,
    waveforms,
    frameUrl,
  }: {
    clip: Clip;
    kind: TrackKind;
    laneId: string;
    controller: TimelineController;
    waveforms: WaveformLoader;
    frameUrl: (mediaId: string, time: number, width: number) => string;
  } = $props();

  const asset = $derived(clip.kind === 'media' ? controller.media.get(clip.mediaId) : undefined);
  const selected = $derived(controller.session.selectedClipIds.includes(clip.id));
  const name = $derived(
    clip.kind === 'caption' ? clip.text : (clip.label ?? asset?.name ?? 'Colour')
  );
  const speed = $derived(clip.kind === 'media' && clip.speed !== 1 ? `${clip.speed}x` : null);
  const tone = $derived(
    kind === 'audio'
      ? 'border-success-line bg-success-soft'
      : kind === 'caption'
        ? 'border-warn-line bg-warn-soft'
        : 'border-accent-line bg-accent-soft'
  );

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const edge = e.target instanceof HTMLElement ? e.target.dataset.edge : undefined;
    (e.currentTarget as HTMLElement).focus({ preventScroll: true });
    controller.startDrag(clip.id, (edge ?? 'body') as Zone, e.clientX, laneId, {
      additive: e.shiftKey || e.ctrlKey || e.metaKey,
      alone: e.altKey,
    });
  }
</script>

<button
  type="button"
  data-clip={clip.id}
  aria-pressed={selected}
  aria-label="{name}, {clipDuration(clip).toFixed(2)} seconds"
  title={name}
  class={[
    'absolute inset-y-0.5 touch-none overflow-hidden rounded-chip border text-left',
    tone,
    selected && 'ring-2 ring-accent',
    !clip.enabled && 'opacity-40',
  ]}
  style:left="{clip.timelineIn * controller.pps}px"
  style:width="{Math.max(2, clipDuration(clip) * controller.pps)}px"
  style:background-color={clip.kind === 'color' ? clip.color : undefined}
  {onpointerdown}
  onclick={(e) => {
    // A pointer press selected already; this is the keyboard.
    if (e.detail === 0) controller.select(clip.id, { additive: e.shiftKey, alone: e.altKey });
  }}
>
  {#if clip.kind === 'media'}
    {#if kind === 'video' && asset && asset.kind !== 'audio'}
      <Filmstrip
        {clip}
        pps={controller.pps}
        from={controller.visible.start}
        to={controller.visible.end}
        {frameUrl}
      />
    {/if}
    {#if asset?.hasAudio && clip.volume > 0}
      <Waveform
        {clip}
        duration={asset.duration}
        pps={controller.pps}
        from={controller.visible.start}
        to={controller.visible.end}
        loader={waveforms}
      />
    {/if}
  {/if}
  <span class="relative mx-2 block truncate text-caption text-fg-1">
    {name}
    {#if speed}<span class="text-fg-2">{speed}</span>{/if}
  </span>
  <span data-edge="head" class="absolute inset-y-0 left-0 w-1.5 cursor-ew-resize hover:bg-accent"
  ></span>
  <span data-edge="tail" class="absolute inset-y-0 right-0 w-1.5 cursor-ew-resize hover:bg-accent"
  ></span>
</button>
