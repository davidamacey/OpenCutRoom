<!--
  The programme monitor: the working cut played by Scarlet's stream player, with the transport. Before/After and the
  source monitor lie over it.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import MaskOverlay from '#lib/components/masks/MaskOverlay.svelte';
  import CompareMonitor from '#lib/components/review/CompareMonitor.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { sourceHasKeys } from '#lib/editor/source.svelte.js';
  import { typingTarget } from '#lib/keys.js';
  import { PlayerController } from '#lib/player/controller.svelte.js';
  import { onPress } from '#lib/player/focus.js';
  import { playerCommand } from '#lib/player/keys.js';
  import { spaceIsTaken } from '#lib/player/space.js';
  import { LatestImage } from '#lib/player/latestImage.svelte.js';
  import { cutStillUrl } from '#lib/player/still.js';
  import { timecode } from '#lib/player/timecode.js';
  import { reviewState } from '#lib/review/review.svelte.js';
  import Meters from './Meters.svelte';
  import SafeZones from './SafeZones.svelte';
  import SourceMonitor from './SourceMonitor.svelte';
  import TimecodeField from './TimecodeField.svelte';
  import type { Snippet } from 'svelte';

  let { children }: { children?: Snippet } = $props();
  import TrimView from '#lib/components/timeline/TrimView.svelte';

  const session = editorSession();
  const review = reviewState();
  const player = new PlayerController(session);
  let video = $state<HTMLVideoElement>();

  /** Changes when the picture does: a new version, mix or format. The controller decides how to follow it. */
  const streamKey = $derived.by(() => {
    const { project, shown: timeline, playbackWindows } = session;
    if (!project || !timeline) return '';
    const { fps, width, height, sampleRate } = project.settings;
    return `${project.id}/${project.branch}/${timeline.version}/${fps}/${width}x${height}/${sampleRate}/${playbackWindows}`;
  });
  /** The engine's still of the frame under the playhead, while the stream has none decoded there. */
  const still = $derived.by(() => {
    const { project, shown: timeline } = session;
    if (player.picture || player.error || !project || !timeline || !player.duration) return null;
    // The length comes from the same version as the id: `player.duration` follows the stream, a step behind an edit.
    return cutStillUrl((path) => engine.fileUrl(path), project, timeline, session.playhead);
  });
  /** A scrub asks for the newest still once the one on screen has loaded, not one per frame crossed. */
  const stillImage = new LatestImage();
  $effect(() => stillImage.want(still));
  /** From 1600 px the source monitor sits beside the programme; narrower, it lies over it. */
  const wide = new MediaQuery('min-width: 100rem');
  const split = $derived(
    wide.current && session.sourceMediaId !== null && review.comparison === null
  );
  const covered = $derived(
    review.comparison !== null || (session.sourceMediaId !== null && !split)
  );

  $effect(() => {
    if (video) return player.attach(video);
  });
  $effect(() => {
    if (video && streamKey) untrack(() => player.refresh());
  });
  $effect(() => {
    session.sideBySide = split;
  });
  $effect(() => {
    const { direction, rate } = player.shuttle;
    session.shuttleRate = direction < 0 ? -rate : rate;
  });
  // One picture plays at a time: the programme stops when the source takes over.
  $effect(() => {
    if (covered || sourceHasKeys(session)) untrack(() => player.pause());
  });

  function onkeydown(e: KeyboardEvent) {
    if (covered || sourceHasKeys(session) || e.defaultPrevented || typingTarget(e.target)) return;
    const command = playerCommand(e);
    if (!command || (e.key === ' ' && spaceIsTaken(e.target))) return;
    if (command === 'toggle') {
      if (!e.repeat) player.toggle();
    } else if (command === 'j' || command === 'k' || command === 'l') {
      if (!e.repeat) player.press(command);
    } else if (command === 'frameBack' || command === 'frameForward') {
      player.step(command === 'frameBack' ? -1 : 1);
    } else if (command === 'secondBack' || command === 'secondForward') {
      player.seek(session.playhead + (command === 'secondBack' ? -1 : 1));
    } else if (command === 'start') player.seek(0);
    else player.seek(player.duration);
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<section aria-label="Player" data-timeline-keys class="flex min-h-0 flex-1 flex-col">
  <!-- Side by side, the programme takes the right half and the source monitor the left. -->
  <div
    class={[
      'relative aspect-video min-h-0 bg-black lg:aspect-auto lg:flex-1',
      split && 'w-1/2 self-end',
    ]}
    {@attach onPress(() => (session.sourceFocused = false))}
  >
    <video
      bind:this={video}
      class="absolute inset-0 size-full object-contain"
      playsinline
      preload="auto"
      aria-label="The cut"
      onclick={() => player.toggle()}
    >
      <track kind="captions" />
    </video>
    {#if stillImage.shown}
      <img
        src={stillImage.shown}
        onload={() => stillImage.settled()}
        onerror={() => stillImage.settled()}
        alt=""
        class="pointer-events-none absolute inset-0 size-full object-contain"
        data-testid="monitor-still"
      />
    {/if}
    {#if player.waiting && !player.error}
      <p
        role="status"
        class="pointer-events-none absolute top-2 left-2 flex items-center gap-2 rounded-control bg-black/75 px-2 py-1 text-meta text-fg-1"
      >
        <Icon name="loader-circle" class="animate-spin" />
        Rendering the preview
      </p>
    {/if}
    {#if player.error}
      <div class="absolute inset-0 flex items-center justify-center bg-black/75 p-4">
        <ErrorState message={player.error} onretry={() => player.load()} />
      </div>
    {:else if session.shown && !player.duration}
      <p
        class="absolute inset-0 flex items-center justify-center p-4 text-center text-body text-fg-2"
      >
        Nothing in the cut yet. Drag a file from Media onto a track, or open it here and press
        Append.
      </p>
    {/if}
    <MaskOverlay {player} {covered} />
    <SafeZones />
    {#if split && !session.sourceFocused}
      <div class="pointer-events-none absolute inset-0 border-2 border-accent"></div>
    {/if}
    {#if review.comparison}
      <CompareMonitor />
    {:else if session.sourceMediaId}
      <SourceMonitor mediaId={session.sourceMediaId} {split} />
    {/if}
    <TrimView />
  </div>

  <div
    class={[
      'flex flex-wrap items-center justify-center gap-1 border-b border-line px-2 py-1',
      split && 'w-1/2 self-end',
    ]}
    {@attach onPress(() => (session.sourceFocused = false))}
  >
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Go to start"
      disabled={covered}
      onclick={() => player.seek(0)}
    >
      <Icon name="skip-back" />
    </button>
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Back one frame"
      disabled={covered}
      onclick={() => player.step(-1)}
    >
      <Icon name="chevron-left" />
    </button>
    <button
      type="button"
      class="btn-sm btn-icon"
      aria-label={player.playing ? 'Pause' : 'Play'}
      disabled={covered || !player.duration}
      onclick={() => player.toggle()}
    >
      <Icon name={player.playing ? 'pause' : 'play'} />
    </button>
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Forward one frame"
      disabled={covered}
      onclick={() => player.step(1)}
    >
      <Icon name="chevron-right" />
    </button>
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon"
      aria-label="Go to end"
      disabled={covered}
      onclick={() => player.seek(player.duration)}
    >
      <Icon name="skip-forward" />
    </button>
    <p class="ml-2 font-mono text-meta tabular-nums">
      <span>
        <TimecodeField
          time={session.playhead}
          fps={player.fps}
          disabled={review.comparison !== null}
        />
      </span>
      <span class="text-fg-3">/ {timecode(player.duration, player.fps)}</span>
    </p>
    {#if player.shuttle.direction < 0 || player.shuttle.rate > 1}
      <span class="chip chip-accent">
        {player.shuttle.direction < 0 ? 'Reverse ' : ''}{player.shuttle.rate}x
      </span>
    {/if}
  </div>
  <!-- One row for the sound level and the scopes, so the picture keeps the height. -->
  <div class="flex shrink-0 flex-wrap items-start border-b border-line">
    <Meters media={video} />
    {@render children?.()}
  </div>
</section>
