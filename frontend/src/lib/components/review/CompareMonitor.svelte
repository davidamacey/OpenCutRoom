<!--
  Before or After of one review row, over the programme monitor: the chosen version streamed for just that stretch
  (Scarlet's ChangeClip, with its stream path used for every length). Space plays, \ switches sides and Escape closes
  it; the timeline takes no keys while it is open.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engineError } from '#lib/engine/client.js';
  import { typingTarget } from '#lib/keys.js';
  import { formatTime } from '#lib/format.js';
  import { spaceIsTaken } from '#lib/player/space.js';
  import { openVersionStream } from '#lib/player/stream.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import type { CutStreamSession } from '#lib/scarlet/cutStream.js';

  const SIDES = [
    { value: 'before', label: 'Before' },
    { value: 'after', label: 'After' },
  ];

  const session = editorSession();
  const review = reviewState();

  let video = $state<HTMLVideoElement>();
  let stream: CutStreamSession | undefined;
  let error = $state<string | null>(null);
  let time = $state(0);
  let playing = $state(false);

  const range = $derived(review.comparison?.range);

  $effect(() => {
    const element = video;
    const comparison = review.comparison;
    const project = untrack(() => session.project);
    if (!element || !comparison || !project) return;
    error = null;
    time = comparison.range.start;
    try {
      stream = openVersionStream(element, {
        project,
        timeline: comparison.timeline,
        range: comparison.range,
        start: comparison.range.start,
        fail: (reason) => (error = engineError(reason)),
      });
      play(element);
    } catch (reason) {
      error = engineError(reason);
    }
    return () => {
      stream?.dispose();
      stream = undefined;
    };
  });

  function play(element: HTMLVideoElement) {
    // A refused play leaves it paused with the Play button showing.
    element.play().catch(() => (playing = false));
  }

  function toggle() {
    if (!video || !range) return;
    if (!video.paused) return video.pause();
    if (video.ended || time >= range.end - 0.05) {
      time = range.start;
      stream?.seek(range.start);
      if (video.readyState >= 1) video.currentTime = range.start;
    }
    play(video);
  }

  function side(value: string) {
    const comparison = review.comparison;
    if (comparison && value !== comparison.side)
      void review.play(comparison.item, value as 'before' | 'after');
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || typingTarget(e.target)) return;
    if (e.key === ' ') {
      if (spaceIsTaken(e.target)) return;
      if (!e.repeat) toggle();
    } else if (e.key === '\\') side(review.comparison?.side === 'before' ? 'after' : 'before');
    else if (e.key === 'Escape') review.close();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

{#if review.comparison && range}
  <div class="absolute inset-0 flex flex-col bg-black">
    <div class="relative min-h-0 flex-1">
      <video
        bind:this={video}
        class="absolute inset-0 size-full object-contain"
        playsinline
        preload="auto"
        aria-label={review.comparison.side === 'before' ? 'Before the edit' : 'After the edit'}
        onclick={toggle}
        onplay={() => (playing = true)}
        onpause={() => (playing = false)}
        ontimeupdate={() => (time = stream?.sourceTime() ?? time)}
      >
        <track kind="captions" />
      </video>
      {#if error}
        <div class="absolute inset-0 flex items-center justify-center bg-black/75 p-4">
          <ErrorState message={error} />
        </div>
      {/if}
    </div>
    <div class="flex flex-wrap items-center justify-center gap-2 bg-surface-1 px-2 py-1">
      <button
        type="button"
        class="btn-sm btn-icon"
        aria-label={playing ? 'Pause' : 'Play'}
        onclick={toggle}
      >
        <Icon name={playing ? 'pause' : 'play'} />
      </button>
      <Segmented options={SIDES} value={review.comparison.side} label="Side" onchange={side} />
      <span class="font-mono text-meta tabular-nums">
        {formatTime(Math.max(0, time - range.start))}
        <span class="text-fg-3">/ {formatTime(range.end - range.start)}</span>
      </span>
      <span class="min-w-0 truncate text-meta text-fg-2">{review.comparison.item.label}</span>
      <button
        type="button"
        class="btn-sm btn-ghost btn-icon"
        aria-label="Close the comparison"
        onclick={() => review.close()}
      >
        <Icon name="x" />
      </button>
    </div>
  </div>
{/if}
