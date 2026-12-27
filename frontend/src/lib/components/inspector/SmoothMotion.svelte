<!-- Smooth slow motion for a slowed video clip: the server draws the pictures in between and proposes the swap. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { startSmooth } from '#lib/api/motion.js';
  import type { EditorSession } from '#lib/editor/session.svelte.js';
  import Proposed from '../voice/Proposed.svelte';

  let {
    clipId,
    session,
  }: { clipId: string; session: Pick<EditorSession, 'projectId' | 'project' | 'panel'> } = $props();

  let done = $state<string | null>(null);
  const run = new JobFollower();
  onDestroy(() => run.stop());

  async function smooth() {
    done = null;
    const mix = session.project?.branch;
    if (await run.run(() => startSmooth(session.projectId, clipId, mix))) {
      done = 'The smooth copy waits in Review. Keep it to put it in the cut.';
    }
  }
</script>

<button type="button" class="btn-sm self-start" disabled={run.active} onclick={() => void smooth()}>
  Make the slow motion smooth
</button>
<p class="text-meta text-fg-2">
  Draws the missing pictures in between, for up to 60 seconds as the clip plays. It can take many
  minutes.
</p>
<Proposed {run} {done} {session} />
