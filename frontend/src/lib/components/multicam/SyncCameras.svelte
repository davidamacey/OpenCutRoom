<!--
  Before the cameras are synced: pick the video files that are cameras and ask the assistant to line them up.
-->
<script lang="ts">
  import type { MediaAsset } from '@scarlet/timeline';
  import { requestRun } from '#lib/chat/agentChoices.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { chatStore } from '#lib/editor/shared.js';
  import { engineError } from '#lib/engine/client.js';
  import { MAX_ANGLES } from '#lib/multicam/angles.js';
  import { syncRequest } from '#lib/multicam/request.js';

  let { videos }: { videos: readonly MediaAsset[] } = $props();

  const session = editorSession();
  const store = chatStore();
  /** The files the editor unticked. */
  let left = $state<string[]>([]);
  let sending = $state(false);
  let error = $state<string | null>(null);
  const chosen = $derived(videos.filter((m) => !left.includes(m.id)));

  async function send() {
    sending = true;
    error = null;
    try {
      const run = requestRun(store.hosts, session.project?.chatModel);
      await store.send(syncRequest(chosen), run, {
        version: session.timeline?.version,
        playhead: session.place.playhead,
        // The sync rebuilds the whole cut, which the engine refuses for a request about a marked part.
        range: null,
        clipIds: [],
      });
      session.panel = 'chat';
    } catch (e) {
      error = engineError(e);
    } finally {
      sending = false;
    }
  }
</script>

<p class="text-meta text-fg-2">
  Tick the video files that show the same moment from different cameras. The assistant lines them up
  by their sound. This replaces the cut of this mix; check the result in Review.
</p>
<ul class="flex flex-col gap-1">
  {#each videos as video (video.id)}
    <li>
      <label class="flex items-center gap-2 text-control">
        <input
          type="checkbox"
          checked={!left.includes(video.id)}
          onchange={(e) =>
            (left = e.currentTarget.checked
              ? left.filter((id) => id !== video.id)
              : [...left, video.id])}
        />
        <span class="min-w-0 truncate">{video.name}</span>
      </label>
    </li>
  {/each}
</ul>
{#if chosen.length < 2 || chosen.length > MAX_ANGLES}
  <p class="text-meta text-warn-text">Tick two to {MAX_ANGLES} cameras.</p>
{/if}
{#if error}<p class="text-meta text-danger-text" role="alert">{error}</p>{/if}
<button
  type="button"
  class="btn-sm self-start"
  disabled={sending || !store.hostsLoaded || chosen.length < 2 || chosen.length > MAX_ANGLES}
  onclick={() => void send()}
>
  Sync the cameras
</button>
