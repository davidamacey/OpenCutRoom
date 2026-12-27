<!--
  The angle viewer: every synced camera at the player's time. A click on one, or its number, cuts to it from the
  playhead to the next cut; the sound stays as it is.
-->
<script lang="ts">
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { typingTarget } from '#lib/keys.js';
  import { MAX_ANGLES, onAir, readAngles, switchOps, type Angle } from '#lib/multicam/angles.js';
  import { playingCameras } from '#lib/multicam/follow.js';
  import AngleTile from './AngleTile.svelte';
  import SyncCameras from './SyncCameras.svelte';

  const session = editorSession();
  const timeline = timelineController();

  const open = $derived(session.panel === 'cameras');
  const angles = $derived(timeline.base ? readAngles(timeline.base) : []);
  const shown = $derived(angles.slice(0, MAX_ANGLES));
  const live = $derived(timeline.base ? onAir(timeline.base, session.playhead) : null);
  const playing = $derived(
    playingCameras(
      shown.map((a) => a.mediaId),
      live
    )
  );
  const videos = $derived((session.project?.media ?? []).filter((m) => m.kind === 'video'));
  const fps = $derived(session.project?.settings.fps ?? 30);

  function cut(angle: Angle) {
    const project = session.project;
    if (!project) return;
    const time = session.playhead;
    void timeline.edit((current) => {
      // The camera as this timeline has it: an edit queued before may have cut its track.
      const now = readAngles(current).find((a) => a.mediaId === angle.mediaId) ?? angle;
      return switchOps(current, project.media, project.settings, now, time);
    }, `Cut to ${angle.name}`);
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open || e.defaultPrevented || e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
    if (typingTarget(e.target) || !/^[1-9]$/.test(e.key)) return;
    const angle = shown[Number(e.key) - 1];
    if (!angle) return;
    e.preventDefault();
    cut(angle);
  }
</script>

<svelte:window {onkeydown} />

<section aria-label="Cameras" class="flex h-full min-h-0 flex-col gap-2 overflow-y-auto p-2">
  <h2 class="text-control font-semibold">Cameras</h2>
  {#if !open}
    <!-- No picture is loaded for a tab nobody sees. -->
  {:else if shown.length}
    <p class="text-meta text-fg-2">
      Press a camera or its number to cut to it from the playhead to the next cut.
    </p>
    <div class={['grid gap-1', shown.length > 4 ? 'grid-cols-3' : 'grid-cols-2']}>
      {#each shown as angle, i (angle.mediaId)}
        <AngleTile
          {angle}
          number={i + 1}
          onAir={angle.mediaId === live}
          live={playing.has(angle.mediaId)}
          {fps}
          onpick={() => cut(angle)}
        />
      {/each}
    </div>
    {#if angles.length > MAX_ANGLES}
      <p class="text-meta text-fg-2">
        The first {MAX_ANGLES} of {angles.length} cameras are shown. Ask the assistant for the others.
      </p>
    {/if}
  {:else}
    <SyncCameras {videos} />
  {/if}
</section>
