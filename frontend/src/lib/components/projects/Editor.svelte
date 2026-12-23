<!--
  The editor of one project: media on the left, the player and the review in the middle, the assistant, the
  transcript, quick edits and the clip inspector on the right, the mixes bar and the timeline below. The page makes
  a fresh one per project.
-->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import ChatPanel from '#lib/components/chat/ChatPanel.svelte';
  import { exportQuery } from '#lib/components/export/options.js';
  import MediaBin from '#lib/components/media/MediaBin.svelte';
  import Player from '#lib/components/player/Player.svelte';
  import QuickActions from '#lib/components/quick/QuickActions.svelte';
  import ReviewList from '#lib/components/review/ReviewList.svelte';
  import Timeline from '#lib/components/timeline/Timeline.svelte';
  import TranscriptPanel from '#lib/components/transcript/TranscriptPanel.svelte';
  import ClipInspector from '#lib/components/inspector/ClipInspector.svelte';
  import MixesBar from '#lib/components/mixes/MixesBar.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import { ChatStore } from '#lib/chat/chatStore.svelte.js';
  import { EditorSession, provideEditorSession } from '#lib/editor/session.svelte.js';
  import { provideEditorShared } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { engineEvents } from '#lib/engine/events.svelte.js';
  import { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { provideReview, ReviewState } from '#lib/review/review.svelte.js';
  import { parseEditorLink } from '#lib/suite/pick.js';

  let { projectId }: { projectId: string } = $props();

  const session = provideEditorSession(new EditorSession(untrack(() => projectId)));
  const review = provideReview(new ReviewState(session));
  const { chat } = provideEditorShared({
    chat: new ChatStore(session.projectId),
    timeline: new TimelineController(session, engine),
  });
  const SIDE_TABS = [
    { id: 'chat', label: 'Assistant' },
    { id: 'transcript', label: 'Transcript' },
    { id: 'quick', label: 'Quick edits' },
    { id: 'clip', label: 'Clip' },
  ];
  let side = $state('chat');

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

<svelte:head>
  <title>{session.project?.name ?? 'Project'} | OpenCutRoom</title>
</svelte:head>

<div class="flex flex-col lg:h-dvh">
  <header class="flex items-center gap-2 border-b border-line px-2 py-1">
    <a href="/" class="btn-sm btn-ghost btn-icon" aria-label="Back to projects">
      <Icon name="arrow-left" />
    </a>
    <h1 class="min-w-0 flex-1 truncate text-title font-semibold">{session.project?.name ?? ''}</h1>
    <a href="/p/{projectId}/generate" class="btn-sm btn-ghost">Generate</a>
    <a
      href="/p/{projectId}/export?{exportQuery(session.playhead, session.range)}"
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
      class="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[15rem_minmax(0,1fr)_20rem] lg:grid-rows-[minmax(0,1fr)_16rem]"
    >
      <div class="order-3 min-h-0 overflow-y-auto border-line lg:order-none lg:border-r">
        <MediaBin />
      </div>
      <div class="order-1 flex min-h-0 min-w-0 flex-col lg:order-none">
        <div class="flex min-h-0 flex-col lg:flex-[3]"><Player /></div>
        <div class="min-h-0 lg:flex-[2] lg:overflow-y-auto"><ReviewList /></div>
      </div>
      <div
        class="order-4 flex h-[70dvh] min-h-0 flex-col border-line lg:order-none lg:h-auto lg:border-l"
      >
        <Tabs
          items={SIDE_TABS}
          value={side}
          label="Side panel"
          idPrefix="side"
          onselect={(id) => (side = id)}
        />
        <div
          id="side-panel"
          role="tabpanel"
          aria-labelledby="side-tab-{side}"
          class="min-h-0 flex-1 overflow-y-auto"
        >
          <!-- Both stay mounted so a half-written message and a search survive a tab change. -->
          <div class="h-full" hidden={side !== 'chat'}><ChatPanel /></div>
          <div class="h-full" hidden={side !== 'transcript'}><TranscriptPanel /></div>
          <div class="h-full" hidden={side !== 'quick'}><QuickActions /></div>
          <div class="h-full" hidden={side !== 'clip'}><ClipInspector /></div>
        </div>
      </div>
      <div
        class="order-2 min-h-56 min-w-0 overflow-auto border-t border-line lg:order-none lg:col-span-3 lg:min-h-0"
      >
        <MixesBar />
        <Timeline />
      </div>
    </div>
  {/if}
</div>
