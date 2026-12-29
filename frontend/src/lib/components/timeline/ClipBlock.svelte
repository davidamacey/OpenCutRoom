<!-- One clip: its picture or sound, its name, its link and lock, and the two trim handles. -->
<script lang="ts">
  import { clipDuration, isCompoundClip, type Clip, type TrackKind } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { plural } from '#lib/format.js';
  import { pictureEffectName } from '#lib/inspector/effects.js';
  import { DRAG_SLOP_PX, type TimelineController } from '#lib/timeline/controller.svelte.js';
  import { pictureInside } from '#lib/timeline/compound.js';
  import { compoundWaveforms, soundInside } from '#lib/timeline/compoundWaveforms.js';
  import type { Zone } from '#lib/timeline/drag.js';
  import type { WaveformLoader } from '#lib/timeline/waveforms.js';
  import Filmstrip from './Filmstrip.svelte';
  import { Lock } from './trackIcons';
  import Waveform from './Waveform.svelte';

  let {
    clip,
    kind,
    laneId,
    locked = false,
    controller,
    waveforms,
    frameUrl,
  }: {
    clip: Clip;
    kind: TrackKind;
    laneId: string;
    /** On a locked track: drawn as locked, and its edges take no drag. */
    locked?: boolean;
    controller: TimelineController;
    waveforms: WaveformLoader;
    frameUrl: (mediaId: string, time: number, width: number) => string;
  } = $props();

  const asset = $derived(clip.kind === 'media' ? controller.media.get(clip.mediaId) : undefined);
  const selected = $derived(controller.session.selectedClipIds.includes(clip.id));
  const name = $derived(
    clip.kind === 'caption'
      ? clip.text
      : (clip.label ?? asset?.name ?? (clip.kind === 'adjustment' ? 'Adjustment' : 'Colour'))
  );
  const compound = $derived(isCompoundClip(clip));
  /** A compound clip has no file: its small pictures are those of the main picture inside. */
  const pictureUrl = (mediaId: string, time: number, width: number) => {
    if (!compound) return frameUrl(mediaId, time, width);
    const inside = controller.base && pictureInside(controller.base, mediaId, time);
    return inside ? frameUrl(inside.mediaId, inside.time, width) : null;
  };
  // Nor has it sound of its own to read. As a string, so that the tiles are drawn again only when the sounds change.
  const sounds = $derived(
    compound && clip.kind === 'media' && controller.base
      ? JSON.stringify(
          soundInside(controller.base, clip.mediaId, (id) => !!controller.media.get(id)?.hasAudio)
        )
      : null
  );
  const loader = $derived(
    sounds === null ? waveforms : compoundWaveforms(waveforms, JSON.parse(sounds))
  );
  /** What an adjustment clip does to the pictures under it, since it has none of its own to show. */
  const look = $derived(
    clip.kind === 'adjustment'
      ? [
          ...new Set(clip.effects.filter((e) => e.enabled).map((e) => pictureEffectName(e.type))),
        ].join(', ') || 'no effects yet'
      : null
  );
  // Keys a trim left outside the clip still shape it, but have no place on it.
  const onClip = (time: number) => time >= 0 && time <= clipDuration(clip);
  const opacityKeys = $derived(
    clip.kind === 'caption' ? [] : (clip.opacityKeyframes ?? []).filter((k) => onClip(k.time))
  );
  // One mark per moment, however many settings are keyed there.
  const effectKeyTimes = $derived(
    clip.kind !== 'media' && clip.kind !== 'adjustment'
      ? []
      : [
          ...new Set(
            clip.effects
              .filter((e) => e.enabled)
              .flatMap((e) => Object.values(e.keyframes ?? {}).flat())
              .map((k) => k.time)
          ),
        ].filter(onClip)
  );
  const stretch = $derived(controller.pps / controller.picturePps);
  const speed = $derived(clip.kind === 'media' && clip.speed !== 1 ? `${clip.speed}x` : null);
  const tone = $derived(
    kind === 'audio'
      ? 'border-success-line bg-success-soft'
      : kind === 'caption'
        ? 'border-warn-line bg-warn-soft'
        : clip.kind === 'adjustment'
          ? 'border-dashed border-accent bg-surface-3'
          : 'border-accent-line bg-accent-soft'
  );

  /** Where the body was pressed: a release there without a drag moves the playhead to it, as Final Cut does. */
  let pressed: { clientX: number; x: number } | null = null;

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const { left } = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = clip.timelineIn * controller.pps + e.clientX - left;
    if (controller.tool === 'blade') {
      void controller.bladeAt(clip.id, x, e.altKey);
      return;
    }
    const edge = e.target instanceof HTMLElement ? e.target.dataset.edge : undefined;
    pressed = edge ? null : { clientX: e.clientX, x };
    (e.currentTarget as HTMLElement).focus({ preventScroll: true });
    controller.startDrag(clip.id, (edge ?? 'body') as Zone, x, laneId, {
      additive: e.shiftKey || e.ctrlKey || e.metaKey,
      alone: e.altKey,
    });
  }

  function onpointerup(e: PointerEvent) {
    // With a preview the clip was dragged, by a scroll when the pointer kept still.
    if (pressed && !controller.preview && Math.abs(e.clientX - pressed.clientX) < DRAG_SLOP_PX) {
      controller.seekToX(pressed.x);
    }
    pressed = null;
  }

  function oncontextmenu(e: MouseEvent) {
    e.preventDefault();
    // The menu key gives no pointer position: open at the clip.
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const keyboard = e.clientX === 0 && e.clientY === 0;
    controller.openMenu(
      clip.id,
      keyboard ? box.left : e.clientX,
      keyboard ? box.bottom : e.clientY
    );
  }
</script>

<button
  type="button"
  data-clip={clip.id}
  aria-pressed={selected}
  aria-label="{name}{look ? `: ${look}` : ''}{compound ? ', compound clip' : ''}, {clipDuration(
    clip
  ).toFixed(2)} seconds{clip.link ? ', linked' : ''}{locked ? ', locked' : ''}{opacityKeys.length
    ? `, ${plural(opacityKeys.length, 'opacity key')}`
    : ''}{effectKeyTimes.length ? `, ${plural(effectKeyTimes.length, 'effect key')}` : ''}"
  title={look ? `${name}: ${look}` : name}
  class={[
    'absolute inset-y-0.5 touch-none overflow-hidden rounded-chip border text-left',
    tone,
    selected && 'ring-2 ring-accent',
    !clip.enabled && 'opacity-40',
    locked && 'cursor-not-allowed saturate-50',
    controller.tool === 'blade' && !locked && 'cursor-crosshair',
  ]}
  style:left="{clip.timelineIn * controller.pps}px"
  style:width="{Math.max(2, clipDuration(clip) * controller.pps)}px"
  style:background-color={clip.kind === 'color' ? clip.color : undefined}
  {onpointerdown}
  {onpointerup}
  {oncontextmenu}
  ondblclick={() => compound && void controller.openCompound([clip.id])}
  onclick={(e) => {
    // A pointer press selected already; this is the keyboard.
    if (e.detail === 0) controller.select(clip.id, { additive: e.shiftKey, alone: e.altKey });
  }}
>
  {#if clip.kind === 'media'}
    <!-- Drawn at the zoom they were fetched at and stretched to the zoom shown while a zoom gesture runs. -->
    <span
      class="pointer-events-none absolute inset-0 origin-left"
      style:transform={stretch === 1 ? undefined : `scaleX(${stretch})`}
    >
      {#if kind === 'video' && asset && asset.kind !== 'audio'}
        <Filmstrip
          {clip}
          pps={controller.picturePps}
          from={controller.visible.start}
          to={controller.visible.end}
          frameUrl={pictureUrl}
        />
      {/if}
      {#if asset?.hasAudio && clip.volume > 0}
        <Waveform
          {clip}
          duration={asset.duration}
          pps={controller.picturePps}
          from={controller.visible.start}
          to={controller.visible.end}
          {loader}
        />
      {/if}
    </span>
  {/if}
  <span class="relative mx-2 flex items-center gap-1 truncate text-caption text-fg-1">
    {#if clip.link}<span title="Linked: edits take the other side along">
        <Icon name="link-2" size={12} />
      </span>{/if}
    {#if compound}<span title="Compound clip: double-click to open it">
        <Icon name="combine" size={12} />
      </span>{/if}
    {#if locked}<Lock size={12} class="shrink-0" />{/if}
    <span class="truncate">{name}</span>
    {#if look}<span class="truncate text-fg-2">{look}</span>{/if}
    {#if speed}<span class="text-fg-2">{speed}</span>{/if}
  </span>
  {#each opacityKeys as key (key.time)}
    <span
      data-opacity-key
      class="pointer-events-none absolute bottom-0.5 size-1.5 -translate-x-1/2 rotate-45 bg-fg-1"
      style:left="{key.time * controller.pps}px"
    ></span>
  {/each}
  {#each effectKeyTimes as time (time)}
    <span
      data-effect-key
      class="pointer-events-none absolute bottom-2.5 size-1.5 -translate-x-1/2 rotate-45 bg-accent-text"
      style:left="{time * controller.pps}px"
    ></span>
  {/each}
  {#if !locked && controller.tool !== 'blade'}
    <span data-edge="head" class="absolute inset-y-0 left-0 w-1.5 cursor-ew-resize hover:bg-accent"
    ></span>
    <span data-edge="tail" class="absolute inset-y-0 right-0 w-1.5 cursor-ew-resize hover:bg-accent"
    ></span>
  {/if}
</button>
