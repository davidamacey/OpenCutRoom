<!--
  Search the public libraries for free music and sounds, hear a result, and add it with its licence and credit line.
  Nothing is sent before Search is pressed. A sound added at the playhead is a change to review.
-->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { errorMessage } from '#lib/api/http.js';
  import { JobFollower } from '#lib/api/jobFollower.svelte.js';
  import {
    searchSounds,
    soundLibrary,
    startAddSound,
    type AddedSound,
    type LibrarySound,
    type SoundLibrary,
    type SoundQuery,
  } from '#lib/api/sounds.js';
  import { editorSession, type EditorSession } from '#lib/editor/session.svelte.js';
  import { clock } from '#lib/voice/voices.js';
  import Modal from '../Modal.svelte';
  import EmptyState from '../ui/EmptyState.svelte';
  import ErrorState from '../ui/ErrorState.svelte';
  import Icon from '../ui/Icon.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import JobProgress from '../voice/JobProgress.svelte';
  import SoundResult from './SoundResult.svelte';

  let {
    onclose,
    session = editorSession(),
  }: {
    onclose: () => void;
    session?: Pick<EditorSession, 'projectId' | 'project' | 'place' | 'panel'>;
  } = $props();

  const KINDS = [
    { value: 'music', label: 'Music' },
    { value: 'sound_effect', label: 'Sound effects' },
  ];
  const SOURCES = [
    { value: 'openverse', label: 'Openverse' },
    { value: 'freesound', label: 'Freesound' },
  ];
  const id = $props.id();

  let library = $state<SoundLibrary | null>(null);
  let loadError = $state<string | null>(null);
  let words = $state('');
  let sound = $state<SoundQuery['sound']>('music');
  let source = $state<SoundQuery['source']>('openverse');
  /** The search the results belong to: the controls can change before the next one. */
  let shown = $state.raw<SoundQuery | null>(null);
  let items = $state.raw<LibrarySound[]>([]);
  let next = $state<string | null>(null);
  let searching = $state(false);
  let failure = $state<string | null>(null);
  let added = $state.raw<AddedSound | null>(null);
  const run = new JobFollower();
  const closed = new AbortController();

  const sourceName = $derived(SOURCES.find((s) => s.value === source)!.label);

  async function load() {
    loadError = null;
    try {
      library = await soundLibrary();
    } catch (e) {
      loadError = errorMessage(e);
    }
  }

  onMount(() => void load());
  onDestroy(() => {
    closed.abort();
    run.stop();
  });

  async function search(query: SoundQuery, cursor: string | null) {
    if (searching) return;
    searching = true;
    failure = null;
    try {
      const page = await searchSounds(query, cursor, closed.signal);
      items = cursor ? [...items, ...page.items] : page.items;
      next = page.next_cursor ?? null;
      shown = query;
    } catch (e) {
      if (!closed.signal.aborted) failure = errorMessage(e);
    } finally {
      searching = false;
    }
  }

  async function add(item: LibrarySound, at?: number) {
    if (!shown) return;
    added = null;
    const request = {
      source: item.source,
      item_id: item.item_id,
      sound: shown.sound,
      ...(at !== undefined && { at, branch: session.project?.branch }),
    };
    added = (await run.run(() => startAddSound(session.projectId, request))) as AddedSound | null;
  }

  function openReview() {
    session.panel = 'review';
    onclose();
  }
</script>

<Modal title="Free music and sounds" wide {onclose}>
  {#if loadError}
    <ErrorState message={loadError} onretry={() => void load()} />
  {:else if library === null}
    <p class="text-body" role="status">Loading</p>
  {:else if !library.available}
    <EmptyState
      icon="audio-lines"
      title="Free sounds are off"
      description={library.reason ?? undefined}
    >
      {#snippet action()}<a class="btn" href="/settings">Open Settings</a>{/snippet}
    </EmptyState>
  {:else}
    <div class="flex flex-col gap-3">
      <form
        class="flex flex-col gap-2"
        aria-label="Search free sounds"
        onsubmit={(e) => {
          e.preventDefault();
          if (words.trim()) void search({ q: words.trim(), sound, source }, null);
        }}
      >
        <div class="flex flex-wrap gap-2">
          <Segmented
            label="Kind"
            options={KINDS}
            value={sound}
            onchange={(v) => (sound = v as SoundQuery['sound'])}
          />
          <Segmented
            label="Library"
            options={SOURCES}
            value={source}
            onchange={(v) => (source = v as SoundQuery['source'])}
          />
        </div>
        <div class="flex gap-2">
          <input
            class="input min-w-0 flex-1"
            type="search"
            maxlength="200"
            placeholder="calm piano, rain on a tent"
            aria-label="Search words"
            aria-describedby="{id}-leaves"
            bind:value={words}
          />
          <button type="submit" class="btn btn-primary" disabled={!words.trim() || searching}>
            <Icon name="search" />
            {searching ? 'Searching' : 'Search'}
          </button>
        </div>
        <p id="{id}-leaves" class="text-meta text-fg-2">
          Your search words leave the house: they are sent to {sourceName} when you press Search. Leave
          out names of people and places. Playing or adding a result fetches it from the library.
        </p>
      </form>

      {#if failure}<ErrorState message={failure} />{/if}
      <JobProgress {run} />
      {#if added}
        <div class="flex flex-col gap-2 rounded-card border border-line p-3" role="status">
          <div class="flex flex-wrap items-center gap-2">
            <p class="text-body">
              {added.change_id
                ? `“${added.title}” waits in Review. Keep it to put it in the cut.`
                : `“${added.title}” is in the project’s media.`}
            </p>
            {#if added.change_id}
              <button type="button" class="btn-sm" onclick={openReview}>Open Review</button>
            {/if}
          </div>
          {#if added.credit}
            <p class="text-meta text-fg-2">Its licence asks for this line on the closing card:</p>
            <p class="text-body break-words select-all">{added.credit}</p>
          {/if}
          {#if added.preview}
            <p class="text-meta text-fg-2">
              The file is the library’s preview; the original needs an account there.
            </p>
          {/if}
        </div>
      {/if}

      {#if shown && !items.length && !searching}
        <p class="text-body text-fg-2" role="status">
          Nothing found with a licence that fits. Try other words or the other library.
        </p>
      {/if}
      <ul class="flex flex-col gap-2" aria-label="Results">
        {#each items as item, i (i)}
          <SoundResult
            {item}
            busy={run.active}
            at={clock(session.place.playhead)}
            onadd={() => void add(item)}
            onplace={() => void add(item, session.place.playhead)}
          />
        {/each}
      </ul>
      {#if next && shown}
        <button
          type="button"
          class="btn self-center"
          disabled={searching}
          onclick={() => void search(shown!, next)}
        >
          Show more
        </button>
      {/if}
    </div>
  {/if}
</Modal>
