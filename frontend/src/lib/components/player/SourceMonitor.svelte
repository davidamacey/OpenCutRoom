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
  import { formatTimestamp } from '#lib/format.js';
  import { typingTarget } from '#lib/keys.js';
  import { playerCommand } from '#lib/player/keys.js';
  import { SourceTransport } from '#lib/player/sourceTransport.svelte.js';
  import { spaceIsTaken } from '#lib/player/space.js';
  import type { Command } from '#lib/timeline/keyboard.js';
  import { sourceSpan } from '#lib/timeline/placement.js';

  let { mediaId }: { mediaId: string } = $props();

  const session = editorSession();
  const asset = $derived(session.project?.media.find((m) => m.id === mediaId));
  /** The preview copy that failed to load, when the original is tried instead. */
  let noProxy = $state<string | null>(null);
  const src = $derived(
    engine.mediaFileUrl(mediaId, asset?.kind !== 'image' && noProxy !== mediaId)
  );
  let element = $state<HTMLMediaElement | null>(null);
  const timeline = timelineController();
  const marks = $derived(session.source.marksOf(mediaId));
  const span = $derived(asset ? sourceSpan(asset, marks) : null);
  const length = $derived(asset?.duration ?? 0);
  const marked = $derived(marks.in !== undefined || marks.out !== undefined);
  /** The player's keys drive the source while it is open, as in a source/record editor. */
  const transport = $derived(
    element && asset?.kind !== 'image'
      ? new SourceTransport(element, asset?.fps ?? session.project?.settings.fps ?? 30)
      : null
  );
  $effect(() => {
    const current = transport;
    return () => current?.stop();
  });

  function onkeydown(e: KeyboardEvent) {
    if (!transport || e.defaultPrevented || typingTarget(e.target)) return;
    const command = playerCommand(e);
    if (!command || (command === 'toggle' && spaceIsTaken(e.target))) return;
    if (e.repeat && (command === 'toggle' || command === 'j' || command === 'k' || command === 'l'))
      return;
    // Also keeps the native controls of a focused element from acting on the same key.
    e.preventDefault();
    transport.command(command);
  }

  const MARKS: { command: Command; label: string; key: string }[] = [
    { command: 'markIn', label: 'In', key: 'i' },
    { command: 'markOut', label: 'Out', key: 'o' },
  ];
  const PLACE: { command: Command; label: string; key: string; title: string }[] = [
    {
      command: 'insert',
      label: 'Insert',
      key: ',',
      title: 'Insert at the playhead, pushing the rest later',
    },
    { command: 'overwrite', label: 'Overwrite', key: '.', title: 'Overwrite at the playhead' },
    { command: 'append', label: 'Append', key: 'e', title: 'Append to the end of the track' },
  ];

  // A new file starts at its beginning; the transcript and the marks seek this element through the session.
  $effect(() => {
    void mediaId;
    session.source.time = 0;
  });
  $effect(() => {
    const media = element;
    if (!media) return;
    return session.source.onSeek(
      (time) => (media.currentTime = time),
      () => media.currentTime
    );
  });
</script>

<svelte:window {onkeydown} />

<div class="absolute inset-0 bg-black">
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
        onerror={() => (noProxy = mediaId)}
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
      onerror={() => (noProxy = mediaId)}
    >
      <track kind="captions" />
    </video>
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
          {formatTimestamp(span.sourceIn)} to {formatTimestamp(span.sourceOut)}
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
          <Kbd combo={mark.key} />
        </button>
      {/each}
      {#if marked}
        <button type="button" class="btn-sm" onclick={() => void timeline.run('clearRange')}>
          Clear <Kbd combo="x" />
        </button>
      {/if}
      {#each PLACE as place (place.command)}
        <button
          type="button"
          class="btn-sm"
          title={place.title}
          disabled={!span || timeline.busy}
          onclick={() => void timeline.run(place.command)}
        >
          {place.label}
          <Kbd combo={place.key} />
        </button>
      {/each}
    </div>
  </div>
</div>
