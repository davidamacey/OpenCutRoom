<!--
  The editor of one project: media on the left, the player in the middle, the assistant, the transcript, quick edits,
  the clip inspector, the cameras and the review on the right, the mixes bar and the timeline below. On a wide screen
  it fills the window and each panel scrolls on its own; a bar between the upper panels and the timeline resizes them.
  The page makes a fresh one per project.
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import ChatPanel from '#lib/components/chat/ChatPanel.svelte';
  import { exportQuery } from '#lib/components/export/options.js';
  import MediaBin from '#lib/components/media/MediaBin.svelte';
  import MulticamPanel from '#lib/components/multicam/MulticamPanel.svelte';
  import Player from '#lib/components/player/Player.svelte';
  import QuickActions from '#lib/components/quick/QuickActions.svelte';
  import Scopes from '#lib/components/scopes/Scopes.svelte';
  import ReviewList from '#lib/components/review/ReviewList.svelte';
  import Timeline from '#lib/components/timeline/Timeline.svelte';
  import TitleButton from '#lib/components/titles/TitleButton.svelte';
  import TranscriptPanel from '#lib/components/transcript/TranscriptPanel.svelte';
  import ClipInspector from '#lib/components/inspector/ClipInspector.svelte';
  import MixesBar from '#lib/components/mixes/MixesBar.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PanelSplit from './PanelSplit.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { ChatStore } from '#lib/chat/chatStore.svelte.js';
  import { EditorSession, provideEditorSession } from '#lib/editor/session.svelte.js';
  import { provideEditorShared } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { readAngles } from '#lib/multicam/angles.js';
  import { groupItems, listedItems } from '#lib/review/items.js';
  import { provideReview, ReviewState } from '#lib/review/review.svelte.js';
  import { parseEditorLink } from '#lib/suite/pick.js';

  let { projectId }: { projectId: string } = $props();

  const session = provideEditorSession(new EditorSession(untrack(() => projectId)));
  const { chat, timeline } = provideEditorShared({
    chat: new ChatStore(session.projectId),
    timeline: new TimelineController(session, engine),
  });
  const review = provideReview(new ReviewState(session, timeline));
  /** How many edits wait to be kept or rejected. The chat's records tell hand edits apart, so it waits for them. */
  const waiting = $derived(
    chat.loading ? 0 : groupItems(listedItems(review.items, chat.data.changes)).needs_review.length
  );
  /** The camera viewer has a use: synced cameras to cut between, or two videos to sync. */
  const cameras = $derived(
    (session.project?.media ?? []).filter((m) => m.kind === 'video').length > 1 ||
      (timeline.base !== null && readAngles(timeline.base).length > 0)
  );
  const sideTabs = $derived([
    { id: 'chat', label: 'Assistant' },
    { id: 'transcript', label: 'Transcript' },
    { id: 'quick', label: 'Quick edits' },
    { id: 'clip', label: 'Clip' },
    ...(cameras ? [{ id: 'cameras', label: 'Cameras' }] : []),
    { id: 'review', label: 'Review', ...(waiting && { count: waiting, attention: true }) },
  ]);
  /** The timeline's share of the height below the header, in percent. */
  let timelineShare = $state(45);
  let panels = $state<HTMLElement>();
  /** Mixes whose first timeline was asked for, so a failure is not retried on every read. */
  const started: string[] = [];

  // A project nobody has edited yet has no saved timeline: the engine starts its empty one (V1, A1), so there are
  // tracks to drop the first clip on.
  $effect(() => {
    const project = session.project;
    if (!project || session.timeline) return;
    const mix = project.branch ?? 'main';
    if (started.includes(mix)) return;
    started.push(mix);
    untrack(() => void timeline.ensureTimeline());
  });

  $effect(() => {
    void timeline.base;
    untrack(() => timeline.pruneSelection());
  });

  /** An edit shows before it is saved: closing the tab now would lose it, so the browser asks first. */
  function onbeforeunload(e: BeforeUnloadEvent) {
    if (timeline.busy) e.preventDefault();
  }

  onMount(() => {
    // `/p/{id}?media=&t=&end=` (a library link to footage already here): show it in the source monitor, marked.
    const link = parseEditorLink(page.url.searchParams);
    if (link) {
      session.source.cue(link.media, link.t, link.end);
      session.sourceMediaId = link.media;
    }
    const stopSession = session.start();
    const stopReview = review.start();
    const stopChat = chat.start();
    void chat.load();
    return () => {
      stopChat();
      stopReview();
      stopSession();
    };
  });
</script>

<svelte:window {onbeforeunload} />

<svelte:head>
  <title>{session.project?.name ?? 'Project'} | OpenCutRoom</title>
</svelte:head>

<div class="flex flex-col lg:h-dvh lg:overflow-clip">
  <header class="flex items-center gap-2 border-b border-line px-2 py-1">
    <a href="/" class="btn-sm btn-ghost btn-icon" aria-label="Back to projects">
      <Icon name="arrow-left" />
    </a>
    <h1 class="min-w-0 flex-1 truncate text-title font-semibold">{session.project?.name ?? ''}</h1>
    <TitleButton />
    <a href="/p/{projectId}/generate" class="btn-sm btn-ghost">Generate</a>
    <a
      href="/p/{projectId}/export?{exportQuery(session.place.playhead, session.place.range)}"
      class="btn-sm btn-ghost"
    >
      Export
    </a>
    {#if session.project && !engineEvents.connected}
      <span class="chip chip-warn" role="status">Reconnecting</span>
    {/if}
  </header>

  {#if session.error && !session.project}
    <div class="p-4"><ErrorState message={session.error} onretry={() => session.refresh()} /></div>
  {:else}
    <div
      bind:this={panels}
      class="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[15rem_minmax(0,1fr)_20rem] xl:grid-cols-[15rem_minmax(0,1fr)_22rem] lg:grid-rows-[minmax(0,var(--upper))_auto_minmax(0,var(--lower))]"
      style:--upper="{100 - timelineShare}fr"
      style:--lower="{timelineShare}fr"
    >
      <div class="order-3 min-h-0 overflow-y-auto border-line lg:order-none lg:border-r">
        <MediaBin />
      </div>
      <div class="order-1 flex min-h-0 min-w-0 flex-col lg:order-none">
        <Player>
          <Scopes />
        </Player>
      </div>
      <div
        class="order-4 flex h-[70dvh] min-h-0 flex-col border-line lg:order-none lg:h-auto lg:border-l"
      >
        <Tabs
          items={sideTabs}
          value={session.panel}
          label="Side panel"
          idPrefix="side"
          onselect={(id) => (session.panel = id)}
        />
        <div
          id="side-panel"
          role="tabpanel"
          aria-labelledby="side-tab-{session.panel}"
          class="min-h-0 flex-1 overflow-y-auto"
        >
          <!-- All stay mounted so a half-written message and a search survive a tab change. -->
          <div class="h-full" hidden={session.panel !== 'chat'}><ChatPanel /></div>
          <div class="h-full" hidden={session.panel !== 'transcript'}><TranscriptPanel /></div>
          <div class="h-full" hidden={session.panel !== 'quick'}><QuickActions /></div>
          <div class="h-full" hidden={session.panel !== 'clip'}><ClipInspector /></div>
          <div class="h-full" hidden={session.panel !== 'cameras'}><MulticamPanel /></div>
          <div class="h-full" hidden={session.panel !== 'review'}><ReviewList /></div>
        </div>
      </div>
      <div class="hidden border-t border-line lg:col-span-3 lg:block">
        <PanelSplit
          bind:value={timelineShare}
          min={20}
          max={75}
          area={panels}
          label="Resize the timeline"
          controls="editor-timeline"
        />
      </div>
      <div
        id="editor-timeline"
        class="order-2 flex min-h-56 min-w-0 flex-col overflow-auto border-t border-line lg:order-none lg:col-span-3 lg:min-h-0 lg:overflow-hidden lg:border-t-0"
      >
        <MixesBar />
        <div class="min-h-0 flex-1"><Timeline /></div>
      </div>
    </div>
  {/if}
</div>
