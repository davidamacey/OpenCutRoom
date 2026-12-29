<!--
  "Make a video": a sentence, the footage it is made from, and the length, shape and music. Nothing is copied or
  sent until the one approval; then `MakeSteps` does the work and survives a reload.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import DictateButton from '#lib/components/chat/DictateButton.svelte';
  import DraftMemory from '#lib/components/suite/DraftMemory.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import FilePicker from '#lib/components/ui/FilePicker.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import { plural } from '#lib/format.js';
  import {
    listMusic,
    loadRun,
    newRun,
    PICKS_MAX,
    readLibrary,
    saveRun,
    toPick,
    clearRun,
    type LibraryState,
    type MakeRun,
    type Shape,
    type Source,
  } from '#lib/suite/make.js';
  import { Paged } from '#lib/suite/paged.svelte.js';
  import type { Item } from '#lib/suite/types.js';
  import type { MusicTrack } from '#lib/api/generated/types.gen.js';
  import MakePicks from './MakePicks.svelte';
  import MakeSteps from './MakeSteps.svelte';

  /** Called when a project was made, so the list of projects can show it. */
  let { onproject }: { onproject?: () => void } = $props();

  const LENGTHS = [30, 60, 90, 120];
  const SHAPES: Shape[] = ['16:9', '9:16', '1:1', '4:5'];
  const MODES = [
    { value: 'search', label: 'Search' },
    { value: 'album', label: 'Album' },
    { value: 'files', label: 'Files' },
  ];
  const uid = $props.id();

  let library = $state.raw<LibraryState | null>(null);
  let libraryId = $state('');
  let tracks = $state.raw<MusicTrack[]>([]);
  let musicNote = $state<string | null>(null);

  let words = $state('');
  let box = $state<HTMLTextAreaElement>();
  let mode = $state('search');
  let seconds = $state('');
  let shape = $state<Shape>('auto');
  let music = $state('auto');
  let files = $state.raw<File[]>([]);
  let results = $state.raw(new Paged<Item>());
  const removed = new SvelteSet<string>();

  let run = $state.raw<MakeRun | null>(loadRun());

  const ready = $derived(library?.state === 'ready');
  const fromFiles = $derived(!ready || mode === 'files');
  const current = $derived(library?.libraries.find((l) => l.id === libraryId));
  const picks = $derived(
    results.items
      .filter((item) => !removed.has(item.image_id))
      .slice(0, PICKS_MAX)
      .map(toPick)
  );
  const count = $derived(fromFiles ? files.length : picks.length);
  const approvable = $derived(words.trim() !== '' && count > 0);

  async function load() {
    library = null;
    library = await readLibrary();
    choose(library.libraries[0]?.id ?? '');
  }

  function forget() {
    results = new Paged<Item>();
    removed.clear();
  }

  /** Another library: nothing picked or listed from the last one carries over. */
  function choose(id: string) {
    libraryId = id;
    forget();
    tracks = [];
    musicNote = null;
    music = 'auto';
    if (!id) return;
    listMusic(id).then(
      (list) => {
        if (id !== libraryId) return;
        tracks = list.items;
        musicNote = list.note ?? null;
      },
      // Without its music the library still gives footage.
      (e: unknown) => (musicNote = e instanceof Error ? e.message : String(e))
    );
  }

  function approve() {
    if (!approvable) return;
    const names = [...new Set(files.map((f) => f.name))];
    const source: Source = fromFiles
      ? { kind: 'files', names }
      : { kind: 'library', library: libraryId, picks };
    const brief = {
      words: words.trim(),
      seconds: seconds ? Number(seconds) : null,
      shape,
      music,
      musicLibrary: libraryId || undefined,
    };
    run = newRun(brief, source);
    saveRun(run);
  }

  function startOver() {
    clearRun();
    run = null;
    forget();
  }

  onMount(() => void load());
</script>

<section aria-label="Make a video" class="surface mb-4 flex flex-col gap-3 p-3">
  <h2 class="flex items-center gap-2 text-title font-semibold">
    <Icon name="wand-sparkles" /> Make a video
  </h2>

  {#if run}
    <MakeSteps
      {run}
      files={new Map(files.map((f) => [f.name, f]))}
      onclose={startOver}
      {onproject}
    />
  {:else}
    <div>
      <label class="label" for="{uid}-words">What should the video be?</label>
      <textarea
        bind:this={box}
        id="{uid}-words"
        class="input h-auto w-full py-2"
        rows="2"
        maxlength="500"
        placeholder="A minute of our week by the sea, ending at sunset"
        bind:value={words}></textarea>
      <div class="mt-1 flex flex-wrap gap-1"><DictateButton {box} /></div>
    </div>

    <div class="flex flex-wrap items-end gap-3">
      <label class="block">
        <span class="label">Length</span>
        <select class="select" bind:value={seconds}>
          <option value="">Automatic</option>
          {#each LENGTHS as length (length)}
            <option value={String(length)}>{length} seconds</option>
          {/each}
        </select>
      </label>
      <label class="block">
        <span class="label">Shape</span>
        <select class="select" bind:value={shape}>
          <option value="auto">As the footage is</option>
          {#each SHAPES as option (option)}
            <option value={option}>{option}</option>
          {/each}
        </select>
      </label>
      <label class="block min-w-0">
        <span class="label">Music</span>
        <select class="select max-w-full" bind:value={music}>
          <option value="auto">Let the assistant choose</option>
          <option value="none">No music</option>
          {#each tracks as track (track.track_id)}
            <option value={track.track_id} disabled={Boolean(track.unusable)}>
              {track.title}, {track.artist} ({track.licence})
            </option>
          {/each}
        </select>
      </label>
      {#if ready && library && library.libraries.length > 1}
        <label class="block">
          <span class="label">Library</span>
          <select class="select" value={libraryId} onchange={(e) => choose(e.currentTarget.value)}>
            {#each library.libraries as option (option.id)}
              <option value={option.id}>{option.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>
    {#if musicNote}<p class="text-meta text-fg-3">{musicNote}</p>{/if}

    {#if ready}
      <Segmented
        options={MODES}
        value={mode}
        label="Footage"
        showLabel
        onchange={(value) => {
          mode = value;
          forget();
        }}
      />
    {:else if library?.state === 'none'}
      <p class="text-meta text-fg-2">
        With a photo library (OpenProcessor), this box could also find footage from your sentence or
        take an album, and add licensed music.
        <a class="underline" href="/settings">Set one up in Settings</a>.
      </p>
    {:else if library?.state === 'down'}
      <ErrorState message={library.message} onretry={load} />
    {/if}

    {#if !library}
      <p class="text-meta text-fg-3" role="status">Looking for a photo library</p>
    {:else if fromFiles}
      <FilePicker
        label="Video, picture and sound files"
        buttonLabel="Choose files"
        accept="video/*,image/*,audio/*"
        multiple
        onchange={(chosen) => (files = chosen)}
      />
    {:else}
      {#key `${libraryId} ${mode}`}
        <MakePicks
          library={libraryId}
          mode={mode === 'album' ? 'album' : 'search'}
          {words}
          {results}
          {picks}
          onfresh={() => removed.clear()}
          onremove={(id) => removed.add(id)}
        />
      {/key}
    {/if}

    {#if ready && library?.write && current}
      <DraftMemory
        library={current}
        url={library.url}
        words={words.trim()}
        seconds={seconds ? Number(seconds) : null}
      />
    {/if}

    {#if count}
      <p class="text-meta text-fg-2">
        {#if fromFiles}
          Making it creates a project, adds {plural(count, 'file')} to it and asks your assistant to cut
          them.
        {:else}
          Making it creates a project, copies {count === 1 ? 'this' : 'these'}
          {plural(count, 'pick')} from {current?.name} to this server and asks your assistant to cut them.
        {/if}
        The assistant's model is sent your sentence and looks at frames of the footage.
      </p>
    {/if}
    <button
      type="button"
      class="btn btn-primary self-start"
      disabled={!approvable}
      onclick={approve}
    >
      Make the video
    </button>
  {/if}
</section>
