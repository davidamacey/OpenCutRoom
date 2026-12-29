<!-- Tools, edit commands, zoom, adjustment and compound clips, captions in and out, and narration at the playhead. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import AdjustClip from './AdjustClip.svelte';
  import CompoundClip from './CompoundClip.svelte';
  import CaptionImportDialog from './CaptionImportDialog.svelte';
  import MarkersDialog from './MarkersDialog.svelte';
  import NarrationDialog from '#lib/components/voice/NarrationDialog.svelte';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import type { Tool } from '#lib/timeline/drag.js';
  import { replaceWithSource } from '#lib/timeline/fit.js';
  import { keyHint } from '#lib/timeline/keyboard.js';

  let { controller, srtUrl }: { controller: TimelineController; srtUrl: string | null } = $props();

  const TOOLS: { value: Tool; label: string }[] = [
    { value: 'select', label: 'Select' },
    { value: 'blade', label: 'Blade' },
    { value: 'ripple', label: 'Ripple' },
    { value: 'roll', label: 'Roll' },
    { value: 'slip', label: 'Slip' },
    { value: 'slide', label: 'Slide' },
  ];
  const selection = $derived(controller.session.selectedClipIds.length > 0);
  const range = $derived(controller.session.range);
  const source = $derived(!!controller.session.sourceMediaId);
  let narrating = $state(false);
</script>

<!-- On a phone, one row that scrolls sideways, so that the tracks under it stay on the screen. -->
<div
  role="toolbar"
  aria-label="Timeline tools"
  class="relative flex flex-wrap items-center gap-1 border-b p-1 max-md:shrink-0 max-md:flex-nowrap max-md:overflow-x-auto max-md:*:shrink-0 max-md:[&_.btn-sm]:min-w-11 max-md:[&_[role=radio]]:h-11 max-md:[&_[role=radio]]:min-w-11 max-md:[&_[role=radiogroup]]:shrink-0"
>
  <Segmented
    options={TOOLS}
    value={controller.tool}
    label="Drag tool"
    onchange={(value) => (controller.tool = value as Tool)}
  />
  <button type="button" class="btn-sm" onclick={() => controller.run('undo')}>
    <Icon name="undo-2" /> Undo
  </button>
  <button type="button" class="btn-sm" onclick={() => controller.run('redo')}> Redo </button>
  <button
    type="button"
    class="btn-sm"
    title="Split at the playhead ({keyHint('blade')})"
    onclick={() => controller.run('blade')}
  >
    <Icon name="scissors" /> Split
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Delete, leaving the gap ({keyHint('lift')})"
    disabled={!selection && !controller.selectedGap}
    onclick={() => controller.run('lift')}
  >
    <Icon name="trash-2" /> Delete
  </button>
  <button
    type="button"
    class="btn-sm"
    title={selection
      ? `Delete the selected clips and close up their tracks; a music bed or title across them stays (${keyHint('rippleDelete')})`
      : `Delete the marked range from every track and close up (${keyHint('rippleDelete')})`}
    disabled={!selection && !range}
    onclick={() => controller.run('rippleDelete')}
  >
    Ripple delete
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Mark in ({keyHint('markIn')})"
    onclick={() => controller.run('markIn')}
  >
    In
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Mark out ({keyHint('markOut')})"
    onclick={() => controller.run('markOut')}
  >
    Out
  </button>
  {#if range}
    <button
      type="button"
      class="btn-sm"
      title="Clear the range ({keyHint('clearRange')})"
      onclick={() => controller.run('clearRange')}
    >
      <Icon name="x" />
      {(range.end - range.start).toFixed(2)} s marked
    </button>
  {/if}
  <button
    type="button"
    class="btn-sm"
    title="Put the source in the selected clip's place, keeping its length and effects"
    disabled={!source || !selection}
    onclick={() => replaceWithSource(controller, 'replace')}
  >
    Replace
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Play the marked source in the time of the selected clip, gap or range, by changing its speed"
    disabled={!source || (!selection && !controller.selectedGap && !range)}
    onclick={() => replaceWithSource(controller, 'fit')}
  >
    Fit to fill
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Snap ({keyHint('toggleSnap')})"
    aria-pressed={controller.snapping}
    onclick={() => controller.run('toggleSnap')}
  >
    Snap
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Skim: the playhead follows the mouse ({keyHint('toggleSkim')})"
    aria-pressed={controller.skimming}
    onclick={() => controller.run('toggleSkim')}
  >
    Skim
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Select, move and trim a picture with its sound (Alt takes one side)"
    aria-pressed={controller.linking}
    onclick={() => (controller.linking = !controller.linking)}
  >
    <Icon name="link-2" /> Linked
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Place footage as its picture and, linked, its sound on an audio track"
    aria-pressed={controller.soundApart}
    onclick={() => (controller.soundApart = !controller.soundApart)}
  >
    <Icon name="audio-lines" /> Sound apart
  </button>
  <AdjustClip {controller} />
  <CompoundClip {controller} />
  <span class="ml-auto"></span>
  <button
    type="button"
    class="btn-sm btn-icon"
    aria-label="Keyboard shortcuts"
    title="Keyboard shortcuts ({keyHint('shortcuts')})"
    onclick={() => controller.run('shortcuts')}
  >
    <Icon name="keyboard" />
  </button>
  {#if !controller.session.opened.length}
    <label class="btn-sm file-target">
      <Icon name="upload" /> Import SRT
      <input
        type="file"
        accept=".srt"
        class="sr-only"
        onchange={(e) => {
          const input = e.currentTarget;
          const file = input.files?.[0];
          // Cleared so the same file can be picked again.
          if (file) void controller.importSrt(file).finally(() => (input.value = ''));
        }}
      />
    </label>
  {/if}
  {#if srtUrl}
    <a class="btn-sm" href={srtUrl} download><Icon name="download" /> SRT</a>
  {/if}
  <button
    type="button"
    class="btn-sm btn-icon"
    aria-label="Zoom out"
    onclick={() => controller.run('zoomOut')}
  >
    <Icon name="zoom-out" />
  </button>
  <button
    type="button"
    class="btn-sm btn-icon"
    aria-label="Zoom in"
    onclick={() => controller.run('zoomIn')}
  >
    <Icon name="zoom-in" />
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Fit the timeline to the window ({keyHint('fit')})"
    onclick={() => controller.run('fit')}
  >
    Fit
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Markers ({keyHint('addMarker')} adds one at the playhead)"
    onclick={() => (controller.markersOpen = true)}
  >
    <Icon name="tag" /> Markers
  </button>
  <button type="button" class="btn-sm" onclick={() => (narrating = true)}>
    <Icon name="mic" /> Narration
  </button>
</div>
{#if controller.markersOpen}
  <MarkersDialog {controller} onclose={() => (controller.markersOpen = false)} />
{/if}
{#if controller.captionImport}
  <CaptionImportDialog {controller} waiting={controller.captionImport} />
{/if}
{#if narrating}
  <NarrationDialog onclose={() => (narrating = false)} />
{/if}
