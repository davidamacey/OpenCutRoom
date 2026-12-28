<!--
  What is said in the cut, or in the recording shown in the source monitor: click a word to go there, search,
  choose words to cut them out, and move paragraphs or chosen words to put the video in another order. A recording's words the video leaves out are struck through, and can be put back.
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { PENDING_STATES, type Task, type WsEvent } from '@scarlet/shared';
  import { carriesAudio, type MediaAsset, type Timeline } from '@scarlet/timeline';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { engineError, TRANSCRIPTION_NOT_SET_UP } from '#lib/engine/errors.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { plural } from '#lib/format.js';
  import { playedThrough } from '#lib/timeline/compound.js';
  import { queueCut } from '#lib/transcript/cut.js';
  import { groupByTrack, onOuterClips } from '#lib/transcript/heard.js';
  import { paragraphStep, queueMove } from '#lib/transcript/move.js';
  import { paragraphs } from '#lib/transcript/paragraphs.js';
  import { queueRestore } from '#lib/transcript/restore.js';
  import { findMatches, type WordSpan } from '#lib/transcript/search.js';
  import {
    cutWords,
    indexWordTimes,
    mapWords,
    sourceWords,
    speechAssets,
    type MappedWord,
  } from '#lib/transcript/transcriptMap.js';
  import { TranscriptStore } from '#lib/transcript/transcriptStore.svelte.js';
  import { atSourceTimes, selectionCuts } from '#lib/transcript/wordRanges.js';
  import CueLane from '#lib/components/cues/CueLane.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import TranscriptWords from './TranscriptWords.svelte';

  const session = editorSession();
  /** The editor's one timeline controller: cuts queue with the timeline's edits, and the words follow them. */
  const controller = timelineController();
  const store = new TranscriptStore();

  /** The recording shown, or '' for the cut. Follows the source monitor until picked here. */
  let view = $derived(session.sourceMediaId ?? '');
  let query = $state('');
  let step = $state(0);
  let selection = $state<WordSpan | null>(null);
  let extending = $state(false);
  let error = $state<string | null>(null);
  let transcribing = $state<string[]>([]);
  /** When each file's state was last told here, so a list read before then does not overrule it. */
  const told: Record<string, number> = {};
  let news = 0;
  let listRead = 0;
  /** False once the engine says it has no transcriber. */
  let canTranscribe = $state(true);

  const media = $derived(session.project?.media ?? []);
  const recordings = $derived(media.filter(carriesAudio));
  const source = $derived(recordings.find((asset) => asset.id === view));
  const assets = $derived(
    source
      ? [source]
      : speechAssets(controller.base && playedThrough(controller.base).timeline, media)
  );
  const untranscribed = $derived(assets.filter((asset) => !asset.transcriptId));
  /** The files that can be sent to the transcriber here: the one shown, again if it has words. */
  const offered = $derived(source ? [source] : untranscribed);
  const names = $derived(new Map(assets.map((asset) => [asset.id, asset.name])));

  /** The words of `recording`, else of the cut, as `video` plays them, inside its compound clips too. */
  function wordsOn(video: Timeline | null, recording: MediaAsset | undefined): MappedWord[] {
    const played = video && playedThrough(video);
    if (recording) {
      const transcript = store.byMedia.get(recording.id);
      if (!transcript) return [];
      return played
        ? onOuterClips(mapWords(transcript, played.timeline, recording.id), played.outer)
        : sourceWords(transcript);
    }
    if (!played) return [];
    const spoken = speechAssets(played.timeline, media);
    const heard = cutWords(
      played.timeline,
      spoken.flatMap((asset) => store.byMedia.get(asset.id) ?? [])
    );
    return groupByTrack(onOuterClips(heard, played.outer));
  }
  const words = $derived(wordsOn(controller.base, source));
  const trackNames = $derived(new Map(controller.base?.tracks.map((t) => [t.id, t.name])));
  const reading = $derived(paragraphs(words));
  /** The recording's words follow the source monitor while it shows that recording; the cut's follow the playhead. */
  const monitored = $derived(!!source && session.sourceMediaId === source.id);
  const wordAtTime = $derived(indexWordTimes(monitored ? atSourceTimes(words) : words));
  const current = $derived(wordAtTime(monitored ? session.source.time : session.playhead));
  const matches = $derived(findMatches(words, query));
  const hit = $derived(matches.length ? step % matches.length : -1);
  const chosen = $derived(selection ? Math.abs(selection.to - selection.from) + 1 : 0);
  const cuts = $derived(
    selection ? selectionCuts(words, selection.from, selection.to, source ? 'source' : 'cut') : []
  );

  /** Whether the video leaves out any chosen word. Only a recording's own words show those. */
  const canRestore = $derived(
    !!selection &&
      words
        .slice(Math.min(selection.from, selection.to), Math.max(selection.from, selection.to) + 1)
        .some((w) => w.cut)
  );

  $effect(() => {
    const wanted = assets;
    untrack(() => void store.load(wanted));
  });
  // Places chosen in one list of words mean nothing in another: other words, or the same ones playing elsewhere. A
  // save landing changes neither, so words chosen while it was on its way stay chosen.
  const listed = $derived(
    [
      source?.id,
      ...words.map((w) => [w.mediaId, w.word.start, ...w.placements.map((p) => p.start)].join()),
    ].join(';')
  );
  /** Words just moved, chosen again where they are now, so they can be moved on. */
  let landed: WordSpan | null = null;
  $effect(() => {
    void listed;
    selection = landed;
    landed = null;
  });

  // Follows the transcription requests; file progress is the session's.
  onMount(() => {
    // Unknown counts as yes: the request itself then says what is wrong.
    engine
      .settings()
      .then((s) => (canTranscribe = s.transcriptionAvailable !== false))
      .catch(() => {});
    const release = engineEvents.subscribe(session.projectId);
    const off = engineEvents.on((raw) => {
      const event = raw as unknown as WsEvent;
      if (!('projectId' in event) || event.projectId !== session.projectId) return;
      // Sent after every (re)subscribe: an end may have been missed while the socket was down.
      if (event.type === 'project.subscribed') void readTranscriptions();
      if (event.type === 'task.updated' && event.task.kind === 'transcribe') {
        transcriptionChanged(event.task);
      }
    });
    void readTranscriptions();
    return () => {
      off();
      release();
    };
  });

  function setTranscribing(mediaId: string, running: boolean) {
    transcribing = [...transcribing.filter((id) => id !== mediaId), ...(running ? [mediaId] : [])];
  }

  /** What the engine is transcribing now, so a reload or a lost connection shows it as it is. */
  async function readTranscriptions() {
    const read = ++listRead;
    const since = news;
    let tasks: Task[];
    try {
      ({ tasks } = await engine.tasks(session.projectId));
    } catch {
      // The events still say what starts and ends from now on.
      return;
    }
    if (read !== listRead) return;
    const seen: string[] = [];
    // Newest first: a file's latest request is the one that counts.
    for (const task of tasks) {
      const mediaId = task.context.mediaId;
      if (task.kind !== 'transcribe' || !mediaId || seen.includes(mediaId)) continue;
      seen.push(mediaId);
      if ((told[mediaId] ?? 0) <= since) setTranscribing(mediaId, PENDING_STATES.has(task.state));
    }
  }

  function transcriptionChanged(task: Task) {
    const mediaId = task.context.mediaId;
    if (!mediaId) return;
    told[mediaId] = ++news;
    setTranscribing(mediaId, PENDING_STATES.has(task.state));
    if (task.state === 'failed')
      error = task.error ? engineError(task.error) : 'Transcription failed.';
    // The file now names its transcript: read it once, in case the engine sent no file update.
    if (task.state === 'done') void session.refresh();
  }

  async function transcribe(mediaId: string) {
    error = null;
    told[mediaId] = ++news;
    setTranscribing(mediaId, true);
    try {
      await engine.transcribe(mediaId);
    } catch (e) {
      setTranscribing(mediaId, false);
      error = engineError(e);
    }
  }

  function seekWord(index: number) {
    const word = words[index];
    if (!word) return;
    // Source seconds in the monitor, so a word the cut leaves out can be heard too.
    if (monitored) return session.source.seek(word.word.start);
    const placement = word.placements[0];
    if (placement) session.seek(placement.start);
  }

  function goToMatch(by: number) {
    if (!matches.length) return;
    step = (step + by + matches.length) % matches.length;
    seekWord(matches[step].from);
  }

  function markRange() {
    if (!cuts.length) return;
    session.range = { start: cuts[0].start, end: cuts.at(-1)!.end };
    session.seek(cuts[0].start);
  }

  function cut() {
    const shown = controller.base;
    if (!selection || !cuts.length || !shown) return;
    const recording = source;
    const queued = queueCut(
      controller,
      (timeline) => wordsOn(timeline, recording),
      shown,
      selection,
      recording ? 'source' : 'cut'
    );
    if (!queued) return;
    selection = null;
    session.range = null;
  }

  function move(span: WordSpan, before: number) {
    const shown = controller.base;
    if (!shown) return;
    const { now, problem } = queueMove(controller, words, shown, span, before);
    error = problem ?? null;
    if (!now) return;
    landed = now;
    session.range = null;
  }

  /** The paragraphs of the chosen words, one place up or down. */
  const upward = $derived(selection && !source ? paragraphStep(reading, selection, -1) : null);
  const downward = $derived(selection && !source ? paragraphStep(reading, selection, 1) : null);
  function moveStep(to: typeof upward) {
    if (to) move(to.span, to.before);
  }

  function restore() {
    const shown = controller.base;
    if (!selection || !shown) return;
    error = queueRestore(controller, media, words, shown, selection);
    if (error) return;
    selection = null;
    session.range = null;
  }
</script>

<section aria-label="Transcript" class="flex h-full min-h-0 flex-col gap-2 p-2">
  <header class="flex flex-wrap items-center gap-2">
    <select
      class="select min-w-0 flex-1"
      aria-label="Words of"
      value={source?.id ?? ''}
      onchange={(e) => {
        view = e.currentTarget.value;
        step = 0;
      }}
    >
      <option value="">The video</option>
      {#each recordings as asset (asset.id)}
        <option value={asset.id}>{asset.name}</option>
      {/each}
    </select>
    <div class="flex min-w-0 flex-1 items-center gap-1">
      <input
        type="search"
        class="input"
        aria-label="Search the transcript"
        placeholder="Search"
        bind:value={query}
        oninput={() => (step = 0)}
        onkeydown={(e) => {
          if (e.key !== 'Enter' || e.isComposing) return;
          e.preventDefault();
          goToMatch(e.shiftKey ? -1 : 1);
        }}
      />
      {#if query.trim()}
        <span class="text-caption whitespace-nowrap text-fg-3 tabular-nums" role="status">
          {matches.length ? `${hit + 1} of ${matches.length}` : 'No matches'}
        </span>
        <button
          type="button"
          class="btn-sm btn-icon btn-ghost"
          aria-label="Previous match"
          disabled={!matches.length}
          onclick={() => goToMatch(-1)}
        >
          <Icon name="chevron-left" size={14} />
        </button>
        <button
          type="button"
          class="btn-sm btn-icon btn-ghost"
          aria-label="Next match"
          disabled={!matches.length}
          onclick={() => goToMatch(1)}
        >
          <Icon name="chevron-right" size={14} />
        </button>
      {/if}
    </div>
  </header>

  {#if error}
    <p class="text-meta text-danger-text" role="alert">
      {error}
      {#if error === TRANSCRIPTION_NOT_SET_UP}
        <a class="underline" href="/settings">Open Settings</a>
      {/if}
    </p>
  {/if}
  {#each [...store.errors].filter(([id]) => names.has(id)) as [id, message] (id)}
    <p class="text-meta text-danger-text" role="alert">{names.get(id)}: {message}</p>
  {/each}

  <div class="min-h-0 flex-1 overflow-y-auto">
    {#if words.length}
      <TranscriptWords
        paragraphs={reading}
        {names}
        tracks={trackNames}
        {selection}
        {current}
        follow={session.playing}
        {matches}
        {hit}
        {extending}
        onselect={(next) => (selection = next)}
        onseek={seekWord}
        oncut={cut}
        onmove={source ? undefined : move}
        onstep={source ? undefined : (by) => moveStep(by < 0 ? upward : downward)}
      />
    {:else if store.loading}
      <p class="text-meta text-fg-3" role="status">Loading the transcript</p>
    {:else if !untranscribed.length}
      <EmptyState
        icon="audio-lines"
        title="No words to show"
        description="Add footage with speech and its words appear here."
      />
    {/if}

    {#if offered.length}
      {#if !canTranscribe}
        <p class="mt-2 text-meta text-fg-2">
          No transcriber is set up.
          <a class="underline" href="/settings">Add OpenTranscribe in Settings</a>.
        </p>
      {/if}
      <ul class="mt-2 flex flex-col gap-1">
        {#each offered as asset (asset.id)}
          <li class="flex items-center gap-2">
            <span class="min-w-0 flex-1 truncate text-meta text-fg-2">{asset.name}</span>
            {#if transcribing.includes(asset.id)}
              <span class="chip chip-accent">Transcribing</span>
            {:else}
              <button
                type="button"
                class="btn-sm"
                disabled={!canTranscribe}
                onclick={() => void transcribe(asset.id)}
              >
                <Icon name="audio-lines" size={14} />
                {asset.transcriptId ? 'Transcribe again' : 'Transcribe'}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  {#if source}
    <CueLane mediaId={source.id} />
  {/if}

  {#if selection}
    <div class="flex flex-wrap items-center gap-2" role="toolbar" aria-label="Chosen words">
      <span class="text-meta text-fg-2">{plural(chosen, 'word')}</span>
      <button type="button" class="btn-sm btn-primary" disabled={!cuts.length} onclick={cut}>
        <Icon name="scissors" size={14} />
        Cut
      </button>
      {#if canRestore}
        <button type="button" class="btn-sm" onclick={restore}>
          <Icon name="undo-2" size={14} /> Restore
        </button>
      {/if}
      {#if !source}
        <button
          type="button"
          class="btn-sm"
          title="Move the paragraph up (Alt+Up)"
          disabled={!upward}
          onclick={() => moveStep(upward)}
        >
          Move up
        </button>
        <button
          type="button"
          class="btn-sm"
          title="Move the paragraph down (Alt+Down)"
          disabled={!downward}
          onclick={() => moveStep(downward)}
        >
          Move down
        </button>
      {/if}
      <button type="button" class="btn-sm" disabled={!cuts.length} onclick={markRange}>
        <Icon name="crosshair" size={14} /> Mark range
      </button>
      <button
        type="button"
        class="btn-sm"
        aria-pressed={extending}
        onclick={() => (extending = !extending)}
      >
        Extend
      </button>
      <button
        type="button"
        class="btn-sm btn-ghost btn-icon"
        aria-label="Clear the chosen words"
        onclick={() => (selection = null)}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/if}
</section>
