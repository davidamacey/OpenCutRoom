<!--
  Inspector actions for the selected clip's sound: remove noise, or keep or take out one described sound.
  Each proposes a change to review. Unavailable actions say why. A separation differs from run to run, so it
  can be tried again.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { onDestroy, onMount } from 'svelte';
  import { editorSession, type EditorSession } from '#lib/editor/session.svelte.js';
  import { capabilities, startClean, startSeparate, type Capabilities } from '#lib/api/voice.js';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import type { Keep, SeparatePreset } from '#lib/api/generated/types.gen.js';
  import { selectedMediaClip } from '#lib/voice/voices.js';
  import ErrorState from '../ui/ErrorState.svelte';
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

  const QUALITIES: Record<SeparatePreset, string> = {
    fast: 'Fast',
    balanced: 'Balanced',
    best: 'Best',
  };

  let can = $state<Capabilities | null>(null);
  let loadError = $state<string | null>(null);
  let prompt = $state('');
  let preset = $state<SeparatePreset>('balanced');
  let done = $state<string | null>(null);
  /** The last separation made, for another take of it. */
  let last = $state<Take | null>(null);
  const run = new JobFollower();

  interface Take {
    clip: string;
    media: string | undefined;
    prompt: string;
    keep: Keep;
    mix: string | undefined;
  }

  const clip = $derived(selectedMediaClip(session.timeline, session.selectedClipIds));
  const selected = $derived(
    session.timeline?.tracks.flatMap((t) => t.clips).find((c) => c.id === clip)
  );
  const media = $derived(selected?.kind === 'media' ? selected.mediaId : undefined);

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
    done = null;
    const made = Boolean(await run.run(begin));
    if (made) done = 'The new sound waits in Review. Keep it to put it in the cut.';
    return made;
  }

  const mix = $derived(session.project?.branch);
  // A clip that was given other sound since is not the one the take was made from.
  const again = $derived(
    last && last.clip === clip && last.media === media && last.mix === mix ? last : null
  );

  async function clean() {
    last = null;
    await propose(() => startClean(session.projectId, clip!, mix));
  }

  async function separate(take: Take) {
    const begin = () =>
      startSeparate(session.projectId, take.clip, take.prompt, take.keep, preset, take.mix);
    if (await propose(begin)) last = take;
  }
  const fresh = (keep: Keep) => separate({ clip: clip!, media, prompt: prompt.trim(), keep, mix });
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
      <Icon name="ear-off" /> Clean the sound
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
      <label class="flex flex-col gap-1">
        <span class="label">Quality</span>
        <select class="select" bind:value={preset}>
          {#each Object.entries(QUALITIES) as [value, name] (value)}
            <option {value}>{name}</option>
          {/each}
        </select>
      </label>
      <div class="flex flex-wrap gap-2">
        <button
          type="button"
          class="btn-sm"
          disabled={!clip || !prompt.trim() || run.active}
          onclick={() => void fresh('rest')}
        >
          Remove it
        </button>
        <button
          type="button"
          class="btn-sm"
          disabled={!clip || !prompt.trim() || run.active}
          onclick={() => void fresh('sound')}
        >
          Keep only it
        </button>
        {#if again}
          <button
            type="button"
            class="btn-sm"
            disabled={run.active}
            onclick={() => void separate(again)}
          >
            Try another take
          </button>
        {/if}
      </div>
    {:else if can.separate.reason !== can.clean.reason}
      <p class="text-meta">{can.separate.reason}</p>
    {/if}

    <Proposed {run} {done} {session} />
  {/if}
</section>
