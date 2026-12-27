<!--
  One source file over the programme monitor, played from the engine's preview copy, with in and out marks and the
  buttons that put the marked stretch on the timeline (the same commands as I, O, comma, period and E).
-->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import Kbd from '#lib/components/ui/Kbd.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { typingTarget } from '#lib/keys.js';
  import { onPress } from '#lib/player/focus.js';
  import { playerCommand } from '#lib/player/keys.js';
  import { SourceTransport } from '#lib/player/sourceTransport.svelte.js';
  import { spaceIsTaken } from '#lib/player/space.js';
  import { timecode } from '#lib/player/timecode.js';
  import { sourceHasKeys } from '#lib/editor/source.svelte.js';
  import { keyFor, type Command } from '#lib/timeline/keyboard.js';
  import { sourceSpan } from '#lib/timeline/placement.js';

  let { mediaId, split = false }: { mediaId: string; split?: boolean } = $props();

  const session = editorSession();
  const asset = $derived(session.project?.media.find((m) => m.id === mediaId));
  /** The preview copy that failed to load, when the original is tried instead. */
  let noProxy = $state<string | null>(null);
  /** Neither copy would play. */
  let failed = $state(false);
  const src = $derived(
    engine.mediaFileUrl(mediaId, asset?.kind !== 'image' && noProxy !== mediaId)
  );
  let element = $state<HTMLMediaElement | null>(null);
  const timeline = timelineController();
  const marks = $derived(session.source.marksOf(mediaId));
  const span = $derived(asset ? sourceSpan(asset, marks) : null);
  const length = $derived(asset?.duration ?? 0);
  const marked = $derived(marks.in !== undefined || marks.out !== undefined);
  const fps = $derived(asset?.fps ?? session.project?.settings.fps ?? 30);
  /** It takes the player's keys while it is over the programme, or beside it and pressed last. */
  const active = $derived(sourceHasKeys(session));
  const transport = $derived(
    element && asset?.kind !== 'image' ? new SourceTransport(element, fps) : null
  );
  $effect(() => {
    if (!active) transport?.stop();
  });
  $effect(() => {
    void mediaId;
    session.sourceFocused = true;
  });
  $effect(() => {
    const current = transport;
    const detach = current?.attach();
    return () => {
      detach?.();
      current?.stop();
    };
  });

  function onerror() {
    if (noProxy === mediaId) failed = true;
    else noProxy = mediaId;
  }

  function onkeydown(e: KeyboardEvent) {
    if (!transport || !active || e.defaultPrevented || typingTarget(e.target)) return;
    const command = playerCommand(e);
    if (!command || (command === 'toggle' && spaceIsTaken(e.target))) return;
    if (e.repeat && (command === 'toggle' || command === 'j' || command === 'k' || command === 'l'))
      return;
    // Also keeps the native controls of a focused element from acting on the same key.
    e.preventDefault();
    transport.command(command);
  }

  const MARKS: { command: Command; label: string }[] = [
    { command: 'markIn', label: 'In' },
    { command: 'markOut', label: 'Out' },
  ];
  const PLACE: { command: Command; label: string; title: string }[] = [
    { command: 'insert', label: 'Insert', title: 'Insert at the playhead, pushing the rest later' },
    { command: 'overwrite', label: 'Overwrite', title: 'Overwrite at the playhead' },
    { command: 'append', label: 'Append', title: 'Append to the end of the track' },
  ];

  // A new file starts at its beginning, or at the frame cued for it; the transcript and the marks seek this element
  // through the session.
  $effect(() => {
    void mediaId;
    session.source.time = 0;
    failed = false;
  });
  $effect(() => {
    // Registered again for each file, after the element has its new source, so a cued frame lands on that file.
    void mediaId;
    const media = element;
    if (!media) return;
    return session.source.onSeek(
      (time) => (media.currentTime = time),
      () => media.currentTime
    );
  });
</script>

<svelte:window {onkeydown} />

<div
  data-testid="source-monitor"
  data-active={active}
  class={['absolute bg-black', split ? 'inset-y-0 right-full w-full' : 'inset-0']}
  {@attach onPress(() => (session.sourceFocused = true))}
>
  {#if asset?.kind === 'image'}
    <img {src} alt={asset.name} class="size-full object-contain" />
  {:else if asset?.kind === 'audio'}
    <div class="flex size-full items-center justify-center p-4">
      <audio
        {src}
        controls
        class="w-full max-w-md"
        bind:this={element}
        ontimeupdate={(e) => (session.source.time = e.currentTarget.currentTime)}
        {onerror}
      ></audio>
    </div>
  {:else}
    <!-- Source footage has no caption file; its words are in the transcript panel. -->
    <video
      {src}
      controls
      playsinline
      class="size-full object-contain"
      bind:this={element}
      ontimeupdate={(e) => (session.source.time = e.currentTarget.currentTime)}
      {onerror}
    >
      <track kind="captions" />
    </video>
  {/if}
  {#if failed}
    <p
      class="pointer-events-none absolute inset-x-4 top-1/2 text-center text-meta text-danger-text"
      role="alert"
    >
      This file cannot be played in the browser.
    </p>
  {/if}
  {#if marked && length > 0 && asset?.kind !== 'image'}
    <div class="pointer-events-none absolute inset-x-2 bottom-14 h-1 rounded-chip bg-surface-3">
      <div
        class="absolute inset-y-0 rounded-chip bg-accent"
        style:left="{((marks.in ?? 0) / length) * 100}%"
        style:width="{(((marks.out ?? length) - (marks.in ?? 0)) / length) * 100}%"
      ></div>
    </div>
  {/if}
  <div class="absolute inset-x-2 top-2 flex flex-wrap items-start justify-between gap-1">
    <div class="flex min-w-0 items-center gap-2">
      <span class="chip min-w-0"><span class="truncate">{asset?.name ?? 'Source'}</span></span>
      {#if span && marked}
        <span class="chip tabular-nums" role="status">
          {timecode(span.sourceIn, fps)} to {timecode(span.sourceOut, fps)}
        </span>
      {/if}
      {#if transport?.rateLabel}
        <span class="chip chip-accent">{transport.rateLabel}</span>
      {/if}
      <button
        type="button"
        class="btn-sm btn-icon"
        aria-label="Close the source monitor"
        onclick={() => (session.sourceMediaId = null)}
      >
        <Icon name="x" />
      </button>
    </div>
    <div
      role="toolbar"
      aria-label="Source marks and placing"
      class="flex flex-wrap justify-end gap-1"
    >
      {#each MARKS as mark (mark.command)}
        <button
          type="button"
          class="btn-sm"
          disabled={asset?.kind === 'image'}
          onclick={() => void timeline.run(mark.command)}
        >
          {mark.label}
          <Kbd combo={keyFor(mark.command)} />
        </button>
      {/each}
      {#if marked}
        <button type="button" class="btn-sm" onclick={() => void timeline.run('clearRange')}>
          Clear <Kbd combo={keyFor('clearRange')} />
        </button>
      {/if}
      {#each PLACE as place (place.command)}
        <button
          type="button"
          class="btn-sm"
          title={place.title}
          disabled={!span}
          onclick={() => void timeline.run(place.command)}
        >
          {place.label}
          <Kbd combo={keyFor(place.command)} />
        </button>
      {/each}
    </div>
  </div>
  {#if split && active}
    <div class="pointer-events-none absolute inset-0 border-2 border-accent"></div>
  {/if}
</div>
