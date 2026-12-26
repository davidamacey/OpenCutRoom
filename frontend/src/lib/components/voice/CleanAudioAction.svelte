<!--
  Inspector actions for the selected clip's sound: remove noise, or keep or take out one described sound.
  Each proposes a change to review. Unavailable actions say why.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { onDestroy, onMount } from 'svelte';
  import { editorSession, type EditorSession } from '#lib/editor/session.svelte.js';
  import { capabilities, startClean, startSeparate, type Capabilities } from '#lib/api/voice.js';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { selectedMediaClip } from '#lib/voice/voices.js';
  import ErrorState from '../ui/ErrorState.svelte';
  import Icon from '../ui/Icon.svelte';
  import JobProgress from './JobProgress.svelte';

  let {
    session = editorSession(),
  }: {
    session?: Pick<
      EditorSession,
      'projectId' | 'project' | 'timeline' | 'selectedClipIds' | 'panel'
    >;
  } = $props();

  let can = $state<Capabilities | null>(null);
  let loadError = $state<string | null>(null);
  let prompt = $state('');
  let done = $state(false);
  const run = new JobFollower();

  const clip = $derived(selectedMediaClip(session.timeline, session.selectedClipIds));

  async function load() {
    loadError = null;
    try {
      can = await capabilities();
    } catch (e) {
      loadError = errorMessage(e);
    }
  }

  onMount(() => void load());
  onDestroy(() => run.stop());

  async function propose(begin: Parameters<JobFollower['run']>[0]) {
    done = false;
    if (await run.run(begin)) done = true;
  }

  const mix = $derived(session.project?.branch);
  const clean = () => propose(() => startClean(session.projectId, clip!, mix));
  const separate = (keep: 'sound' | 'rest') =>
    propose(() => startSeparate(session.projectId, clip!, prompt.trim(), keep, mix));
</script>

<section class="flex flex-col gap-2" aria-label="Sound tools">
  {#if loadError}
    <ErrorState message={loadError} onretry={() => void load()} />
  {:else if can}
    <button
      type="button"
      class="btn"
      disabled={!clip || !can.clean.ready || run.active}
      onclick={() => void clean()}
    >
      <Icon name="ear-off" /> Clean with OpenAudio
    </button>
    {#if !can.clean.ready}
      <p class="text-meta">{can.clean.reason}</p>
    {:else if !clip}
      <p class="text-meta">Select one video or sound clip.</p>
    {/if}

    {#if can.separate.ready}
      <label class="flex flex-col gap-1">
        <span class="label">One sound, in English</span>
        <input class="input" maxlength="200" placeholder="wind" bind:value={prompt} />
      </label>
      <div class="flex flex-wrap gap-2">
        <button
          type="button"
          class="btn-sm"
          disabled={!clip || !prompt.trim() || run.active}
          onclick={() => void separate('rest')}
        >
          Remove it
        </button>
        <button
          type="button"
          class="btn-sm"
          disabled={!clip || !prompt.trim() || run.active}
          onclick={() => void separate('sound')}
        >
          Keep only it
        </button>
      </div>
    {/if}

    <JobProgress {run} />
    {#if done}
      <div class="flex flex-wrap items-center gap-2" role="status">
        <p class="text-body">The new sound waits in Review. Keep it to put it in the cut.</p>
        <button type="button" class="btn-sm" onclick={() => (session.panel = 'review')}>
          Open Review
        </button>
      </div>
    {/if}
  {/if}
</section>
