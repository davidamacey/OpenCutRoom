<!--
  Everything the selected clip can be given, without the chat: sound, picture, the transition into it, and captions.
  Each change is saved to the engine as timeline ops and undone from the timeline's history.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import TakeSwitcher from '#lib/components/takes/TakeSwitcher.svelte';
  import EditTitle from '#lib/components/titles/EditTitle.svelte';
  import Tabs from '#lib/components/ui/Tabs.svelte';
  import CleanAudioAction from '#lib/components/voice/CleanAudioAction.svelte';
  import FitMusicAction from '#lib/components/voice/FitMusicAction.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTimestamp } from '#lib/format.js';
  import { Inspector } from '#lib/inspector/inspector.svelte.js';
  import type { LookClip } from '#lib/inspector/targets.js';
  import { NOT_INSIDE } from '#lib/timeline/compound.js';
  import CaptionSection from './CaptionSection.svelte';
  import PictureSection from './PictureSection.svelte';
  import SoundSection from './SoundSection.svelte';
  import TransitionSection from './TransitionSection.svelte';

  const inspector = new Inspector(editorSession(), timelineController(), engine);
  const id = $props.id();

  const TABS = [
    { id: 'sound', label: 'Sound' },
    { id: 'picture', label: 'Picture' },
    { id: 'transition', label: 'Transition' },
    { id: 'captions', label: 'Captions' },
  ] as const;
  let tab = $state<(typeof TABS)[number]['id']>('picture');

  const picture = $derived(tab === 'picture' ? inspector.target(tab) : null);
  const media = $derived(tab === 'sound' || tab === 'transition' ? inspector.target(tab) : null);
  const placed = $derived(picture ?? media);
  const inside = $derived(inspector.session.opened.length > 0);
  const noTools = $derived(placed && tab !== 'transition' ? inspector.noTools(placed.clip) : null);
  const nameOf = (clip: LookClip) =>
    clip.kind === 'media'
      ? (inspector.timeline.media.get(clip.mediaId)?.name ?? clip.id)
      : (clip.label ?? 'Adjustment');

  onMount(() => void inspector.loadLibrary());
</script>

<section aria-label="Inspector" class="flex h-full min-h-0 flex-col">
  <Tabs
    items={[...TABS]}
    value={tab}
    label="Inspector"
    idPrefix={id}
    onselect={(next) => (tab = next as typeof tab)}
  />
  <div
    id="{id}-panel"
    role="tabpanel"
    aria-labelledby="{id}-tab-{tab}"
    class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3"
  >
    {#if inspector.session.error && !inspector.timeline.base}
      <p class="text-meta text-danger-text" role="alert">{inspector.session.error}</p>
    {/if}
    {#if inspector.libraryError}
      <p class="text-meta text-danger-text" role="alert">{inspector.libraryError}</p>
    {/if}
    {#if tab !== 'captions' && inspector.selected.length > 1}
      <label>
        <span class="label">{inspector.selected.length} clips selected. Editing</span>
        <select
          class="select"
          value={placed?.clip.id ?? ''}
          onchange={(e) => (inspector.picked = e.currentTarget.value)}
        >
          {#each inspector.selected as item (item.clip.id)}
            <option value={item.clip.id}>
              {item.track.name}: {nameOf(item.clip)}, {formatTimestamp(item.clip.timelineIn)}
            </option>
          {/each}
        </select>
      </label>
    {/if}
    {#if noTools}<p class="text-meta text-fg-2">{noTools}</p>{/if}
    {#key placed?.clip.id}
      {#if inside && (tab === 'captions' || (tab === 'sound' && !media))}
        <p class="text-meta text-fg-2">
          Captions and the video’s loudness are set for all of it. {NOT_INSIDE}
        </p>
      {:else if tab === 'sound'}
        <SoundSection {inspector} placed={media} />
        {#if !noTools}
          <CleanAudioAction />
          <FitMusicAction />
        {/if}
      {:else if tab === 'picture'}
        <PictureSection {inspector} placed={picture} />
        {#if picture?.clip.kind === 'media'}
          <EditTitle clipId={picture.clip.id} />
          {#if !noTools}<TakeSwitcher clipId={picture.clip.id} />{/if}
        {/if}
      {:else if tab === 'transition'}
        <TransitionSection {inspector} placed={media} />
      {:else}
        <CaptionSection {inspector} />
      {/if}
    {/key}
  </div>
</section>
