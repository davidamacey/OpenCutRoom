<!--
  One camera of the angle viewer: its preview copy, muted, held on the player's clock. Pressing it cuts to it.
-->
<script lang="ts">
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { shotAt, type Angle } from '#lib/multicam/angles.js';
  import { follow } from '#lib/multicam/follow.js';

  let {
    angle,
    number,
    onAir,
    live,
    fps,
    onpick,
  }: {
    angle: Angle;
    number: number;
    onAir: boolean;
    /** One of the pictures that play; the rest move on once a second. */
    live: boolean;
    fps: number;
    onpick: () => void;
  } = $props();

  const session = editorSession();
  let video = $state<HTMLVideoElement>();
  /** The preview copy failed to load, so the original is tried. */
  let original = $state(false);
  let failed = $state(false);
  const src = $derived(engine.mediaFileUrl(angle.mediaId, !original));
  const shot = $derived(shotAt(angle, session.playhead));

  function sync() {
    if (!video) return;
    const clock = { playing: session.playing, rate: session.shuttleRate };
    follow(video, shot, clock, live, fps);
  }
  $effect(sync);

  // Let go of the file when the tile goes, so its download does not hold one of the browser's few connections.
  // https://html.spec.whatwg.org/multipage/media.html#best-practices-for-authors-using-media-elements
  $effect(() => {
    const element = video;
    return () => {
      element?.removeAttribute('src');
      element?.load();
    };
  });

  function onerror() {
    if (original) failed = true;
    else original = true;
  }

  function onclick(e: MouseEvent) {
    // After a mouse press Space must play again, not press the camera again.
    if (e.detail) (e.currentTarget as HTMLElement).blur();
    onpick();
  }
</script>

<button
  type="button"
  class={[
    'relative block aspect-video w-full overflow-hidden rounded-control border-2 bg-black',
    onAir ? 'border-accent' : 'border-transparent hover:border-line',
  ]}
  aria-pressed={onAir}
  aria-label="Cut to {angle.name}, camera {number}"
  {onclick}
>
  <video
    bind:this={video}
    {src}
    muted
    playsinline
    preload={live ? 'auto' : 'metadata'}
    class="size-full object-contain"
    onloadedmetadata={sync}
    {onerror}
  ></video>
  <span class="chip absolute top-1 left-1 max-w-[calc(100%-0.5rem)]">
    <span class="font-mono tabular-nums">{number}</span>
    <span class="truncate">{angle.name}</span>
  </span>
  {#if failed || !shot}
    <span class="absolute inset-x-1 bottom-1 rounded-control bg-black/75 text-meta text-fg-2">
      {failed ? 'This file cannot be played here' : 'No picture here'}
    </span>
  {/if}
</button>
