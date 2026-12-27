<!--
  A recording's editing cues under its transcript: sounds, delivery, emotion (when allowed) and language, as light
  chips in time order with their scores. Hints from audio models, not facts. Pressing one moves the source monitor
  there. Codes come from OpenTranscribe and are shown as text only.
-->
<script lang="ts">
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { errorMessage } from '#lib/api/http.js';
  import { formatTimestamp } from '#lib/format.js';
  import { cueStore } from '#lib/cues/cueStore.svelte.js';
  import { CUE_KINDS, filterCues, slotNote, type CueKind } from '#lib/cues/filter.js';
  import Icon from '#lib/components/ui/Icon.svelte';

  let { mediaId }: { mediaId: string } = $props();

  const session = editorSession();
  const fieldId = $props.id();
  let fileUuid = $state('');
  let error = $state('');

  const list = $derived(cueStore.byMedia.get(mediaId));
  const loading = $derived(cueStore.loading.get(mediaId) ?? false);
  const failed = $derived(cueStore.errors.get(mediaId));
  const shown = $derived(list ? filterCues(list.items, cueStore.filter) : []);
  const note = $derived(list ? slotNote(list.slots) : '');
  const monitored = $derived(session.sourceMediaId === mediaId);

  $effect(() => {
    void cueStore.load(session.projectId, mediaId);
  });

  function toggle(kind: CueKind) {
    const kinds = cueStore.filter.kinds;
    cueStore.filter.kinds = kinds.includes(kind)
      ? kinds.filter((k) => k !== kind)
      : [...kinds, kind];
  }

  async function run(action: () => Promise<void>) {
    error = '';
    try {
      await action();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function link(event: SubmitEvent) {
    event.preventDefault();
    const id = fileUuid.trim();
    if (id) void run(() => cueStore.link(session.projectId, mediaId, id));
  }
</script>

{#snippet linkForm()}
  <form class="flex flex-wrap items-center gap-2" onsubmit={link}>
    <label class="text-meta text-fg-2" for="{fieldId}-file">OpenTranscribe file id</label>
    <input
      id="{fieldId}-file"
      class="input min-w-0 flex-1"
      autocomplete="off"
      bind:value={fileUuid}
    />
    <button type="submit" class="btn-sm" disabled={!fileUuid.trim()}>Link</button>
  </form>
{/snippet}

{#if list && list.state !== 'off'}
  <section class="flex flex-col gap-2 border-t border-line pt-2" aria-label="Editing cues">
    <div class="flex flex-wrap items-center gap-2">
      <h3 class="text-meta font-semibold text-fg-2">Cues</h3>
      {#each CUE_KINDS as kind (kind.id)}
        {#if kind.id !== 'emotion' || list.emotion === 'shown'}
          <button
            type="button"
            class="btn-sm"
            aria-pressed={cueStore.filter.kinds.includes(kind.id)}
            onclick={() => toggle(kind.id)}
          >
            {kind.label}
          </button>
        {/if}
      {/each}
      <label class="flex items-center gap-1 text-meta text-fg-3" for="{fieldId}-score">
        Score at least
        <input
          id="{fieldId}-score"
          type="range"
          min="0"
          max="1"
          step="0.05"
          bind:value={cueStore.filter.minScore}
        />
      </label>
      <button
        type="button"
        class="btn-sm"
        aria-pressed={cueStore.markers}
        onclick={() => (cueStore.markers = !cueStore.markers)}
      >
        <Icon name="crosshair" size={14} /> On the timeline
      </button>
      <button
        type="button"
        class="btn-sm btn-ghost btn-icon"
        aria-label="Read the cues again"
        disabled={loading}
        onclick={() => void cueStore.load(session.projectId, mediaId, true)}
      >
        <Icon name="refresh-cw" size={14} />
      </button>
    </div>

    {#if list.state === 'not_set_up'}
      <p class="text-meta text-fg-2">
        Cues appear once the audio engine has heard this file. For OpenTranscribe's, add its backend
        and a service token in <a class="underline" href="/settings">Settings</a>.
      </p>
    {:else if list.state === 'unlinked'}
      {@render linkForm()}
    {:else if list.state === 'withheld'}
      <p class="text-meta text-fg-2" role="status">
        OpenTranscribe holds the cues back until its redaction check has finished.
      </p>
    {:else}
      <p class="text-meta text-fg-3">
        Hints from audio models, with their scores. They can be wrong.
        {#if list.emotion === 'withheld'}Emotion is held back by OpenTranscribe.{/if}
        {#if list.truncated}Only the start of a long recording was read.{/if}
      </p>
      {#if note}<p class="text-meta text-fg-3">{note}</p>{/if}
      {#if shown.length}
        <ul class="flex flex-wrap gap-1">
          {#each shown as cue, i (i)}
            <li>
              <button
                type="button"
                class="chip"
                disabled={!monitored}
                title="{cue.kind} at {formatTimestamp(cue.start)}{cue.score == null
                  ? ''
                  : `, score ${cue.score.toFixed(2)}`}{cue.origin === 'person'
                  ? ', checked by a person'
                  : ''}"
                onclick={() => session.source.seek(cue.start)}
              >
                <span class="tabular-nums text-fg-3">{formatTimestamp(cue.start)}</span>
                {cue.code.replaceAll('_', ' ')}
                {#if cue.score != null}
                  <meter class="h-1 w-6" min="0" max="1" value={cue.score}></meter>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-meta text-fg-3">No cues match the filter.</p>
      {/if}
      {#if list.file_uuid}
        <button
          type="button"
          class="btn-sm btn-ghost self-start"
          onclick={() => void run(() => cueStore.unlink(session.projectId, mediaId))}
        >
          Unlink the OpenTranscribe file
        </button>
      {:else}
        {@render linkForm()}
      {/if}
    {/if}
    {#if failed || error}
      <p class="text-meta break-words text-danger-text" role="alert">{error || failed}</p>
    {/if}
  </section>
{:else if failed}
  <p class="text-meta break-words text-danger-text" role="alert">{failed}</p>
{/if}
