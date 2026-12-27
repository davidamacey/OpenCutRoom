<!--
  Fits the selected song to the video, or to a length: whole bars come out of its middle, so its ending stays.
  Shown for one clip on a sound track. It proposes a change to review.
-->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { startFit } from '#lib/api/voice.js';
  import { editorSession, type EditorSession } from '#lib/editor/session.svelte.js';
  import { selectedMediaClip } from '#lib/voice/voices.js';
  import Icon from '../ui/Icon.svelte';
  import Proposed from './Proposed.svelte';

  let {
    session = editorSession(),
  }: {
    session?: Pick<
      EditorSession,
      'projectId' | 'project' | 'timeline' | 'selectedClipIds' | 'panel'
    >;
  } = $props();

  let seconds = $state<number | null>(null);
  let done = $state<string | null>(null);
  const run = new JobFollower();
  const id = $props.id();

  const clip = $derived.by(() => {
    const picked = selectedMediaClip(session.timeline, session.selectedClipIds);
    const track = session.timeline?.tracks.find((t) => t.clips.some((c) => c.id === picked));
    return track?.kind === 'audio' ? picked : null;
  });
  const wrong = $derived(seconds !== null && !(seconds > 0));

  onDestroy(() => run.stop());

  async function fit() {
    done = null;
    const target = seconds ?? undefined;
    const result = (await run.run(() =>
      startFit(session.projectId, clip!, target, session.project?.branch)
    )) as { length_s: number } | null;
    if (result) {
      done = `The song, now ${result.length_s.toFixed(1)} seconds long, waits in Review. Keep it to put it in the cut.`;
    }
  }
</script>

{#if clip}
  <form
    class="flex flex-col gap-2"
    aria-label="Fit music"
    onsubmit={(e) => {
      e.preventDefault();
      if (!wrong && !run.active) void fit();
    }}
  >
    <label class="flex flex-col gap-1">
      <span class="label">Length of the song (s)</span>
      <input
        class="input"
        type="number"
        min="0"
        step="any"
        placeholder="to the end of the picture"
        aria-describedby="{id}-help"
        bind:value={seconds}
      />
    </label>
    <button type="submit" class="btn" disabled={wrong || run.active}>
      <Icon name="scissors" /> Fit music
    </button>
    <p id="{id}-help" class="text-meta text-fg-2">
      Takes whole bars out of the middle. The intro and the ending stay, at their own speed.
    </p>
    <Proposed {run} {done} {session} />
  </form>
{/if}
