<!--
  Speak a text in an OpenSpeakers voice: hear a short preview, then lay it on a narration track at the
  playhead. The server proposes it as a change to review.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { onDestroy, onMount } from 'svelte';
  import { editorSession, type EditorSession } from '#lib/editor/session.svelte.js';
  import {
    listVoices,
    previewUrl,
    startNarration,
    startPreview,
    type Voice,
  } from '#lib/api/voice.js';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import { byModel, clock, previewText, voiceKey, voiceLabel } from '#lib/voice/voices.js';
  import AiMadeNote from '../gen/AiMadeNote.svelte';
  import LicenceNote from '../gen/LicenceNote.svelte';
  import Modal from '../Modal.svelte';
  import ErrorState from '../ui/ErrorState.svelte';
  import Icon from '../ui/Icon.svelte';
  import JobProgress from './JobProgress.svelte';

  let {
    onclose,
    session = editorSession(),
  }: {
    onclose: () => void;
    session?: Pick<EditorSession, 'projectId' | 'project' | 'place' | 'panel'>;
  } = $props();

  let voices = $state<Voice[] | null>(null);
  let loadError = $state<string | null>(null);
  let chosen = $state('');
  let text = $state('');
  let speed = $state(1);
  let preview = $state<string | null>(null);
  let added = $state<string | null>(null);
  const run = new JobFollower();

  const voice = $derived(voices?.find((v) => voiceKey(v) === chosen) ?? null);
  const length = $derived(Array.from(text.trim()).length);
  const tooLong = $derived(voice !== null && length > voice.max_chars);
  const ready = $derived(voice !== null && length > 0 && !tooLong && !run.active);

  async function load() {
    loadError = null;
    try {
      voices = await listVoices();
      if (voices.length) chosen = voiceKey(voices[0]);
    } catch (e) {
      loadError = errorMessage(e);
    }
  }

  onMount(() => void load());
  onDestroy(() => run.stop());

  const words = (spoken: string) => ({
    model: voice!.model,
    voice: voice!.id,
    text: spoken,
    speed,
  });

  async function hear() {
    preview = null;
    added = null;
    const result = (await run.run(() => startPreview(words(previewText(text))))) as {
      preview_id: string;
    } | null;
    if (result) preview = previewUrl(result.preview_id);
  }

  async function add() {
    added = null;
    const at = session.place.playhead;
    const mix = session.project?.branch;
    const result = await run.run(() =>
      startNarration(session.projectId, words(text.trim()), at, mix)
    );
    if (result)
      added = `The narration for ${clock(at)} waits in Review. Keep it to put it in the cut.`;
  }

  function openReview() {
    session.panel = 'review';
    onclose();
  }
</script>

<Modal title="Narrate" {onclose}>
  {#if loadError}
    <ErrorState message={loadError} onretry={() => void load()} />
  {:else if voices === null}
    <p class="text-body" role="status">Loading voices</p>
  {:else if voices.length === 0}
    <p class="text-body">OpenSpeakers has no voice ready.</p>
  {:else}
    <form
      class="flex flex-col gap-3"
      onsubmit={(e) => {
        e.preventDefault();
        if (ready) void add();
      }}
    >
      <label class="flex flex-col gap-1">
        <span class="label">Text</span>
        <textarea class="input" rows="4" bind:value={text}></textarea>
        {#if voice}
          <span class="text-meta {tooLong ? 'text-danger-text' : ''}">
            {length} of {voice.max_chars} characters
          </span>
        {/if}
      </label>
      <label class="flex flex-col gap-1">
        <span class="label">Voice</span>
        <select class="input" bind:value={chosen}>
          {#each byModel(voices) as group (group.model)}
            <optgroup label={group.name}>
              {#each group.voices as option (voiceKey(option))}
                <option value={voiceKey(option)}>{voiceLabel(option)}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </label>
      {#if voice}
        <div>
          <LicenceNote licence={voice.licence} />
          {#if voice.licence?.credit}<p class="text-meta text-fg-2">{voice.licence.credit}</p>{/if}
        </div>
      {/if}
      <label class="flex flex-col gap-1">
        <span class="label">Speed {speed.toFixed(2)}</span>
        <input type="range" min="0.5" max="2" step="0.05" bind:value={speed} />
      </label>

      {#if preview}
        <audio controls src={preview} class="w-full"></audio>
      {/if}
      <JobProgress {run} />
      <AiMadeNote />
      {#if added}
        <div class="flex flex-wrap items-center gap-2" role="status">
          <p class="text-body">{added}</p>
          <button type="button" class="btn-sm" onclick={openReview}>Open Review</button>
        </div>
      {/if}

      <div class="flex flex-wrap justify-end gap-2">
        <button type="button" class="btn" disabled={!ready} onclick={() => void hear()}>
          <Icon name="play" /> Preview
        </button>
        <button type="submit" class="btn btn-primary" disabled={!ready}>
          <Icon name="mic" /> Add at {clock(session.place.playhead)}
        </button>
      </div>
    </form>
  {/if}
</Modal>
