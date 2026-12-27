<!--
  Make a title from one of our templates or a saved style design, or change a placed one (`clipId`). The engine draws
  it; a preview adds nothing.
-->
<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { clipEnd, findClipLocation } from '@scarlet/timeline';
  import Modal from '#lib/components/Modal.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { timelineController } from '#lib/editor/shared.js';
  import { engine, engineError } from '#lib/engine/client.js';
  import { EPSILON } from '#lib/timeline/overlap.js';
  import { applyTitle } from '#lib/titles/apply.js';
  import { readTitle, type TitleValues } from '#lib/titles/page.js';
  import { titleRoom } from '#lib/titles/place.js';
  import { drawGraphic, type Drawn } from '#lib/titles/render.js';
  import {
    designSources,
    pageSource,
    ready,
    templateSource,
    titleRequest,
    type DesignChoice,
    type TitleSource,
  } from '#lib/titles/source.js';
  import { DEFAULT_LOOK, templateById, TITLE_TEMPLATES } from '#lib/titles/templates.js';
  import TitleFields from './TitleFields.svelte';
  import TitleResult from './TitleResult.svelte';

  let { onclose, clipId }: { onclose: () => void; clipId?: string } = $props();

  const session = editorSession();
  const controller = timelineController();
  const stop = new AbortController();
  const editing = untrack(() => clipId);

  let source = $state.raw<TitleSource | null>(null);
  let designs = $state.raw<DesignChoice[]>([]);
  let picked = $state(TITLE_TEMPLATES[0].id);
  let values = $state.raw<TitleValues>({});
  let look = $state.raw(DEFAULT_LOOK);
  let seconds = $state(0);
  let drawn = $state.raw<Drawn | null>(null);
  let busy = $state<'preview' | 'add' | null>(null);
  let failed = $state<string | null>(null);
  let note = $state<string | null>(null);

  const usable = $derived(!!source && ready(source, values) && seconds > 0 && seconds <= 120);

  function use(next: TitleSource) {
    source = next;
    values = next.values;
    look = next.look ?? DEFAULT_LOOK;
    seconds = next.seconds;
    drawn = null;
    failed = null;
  }

  function pick(id: string) {
    picked = id;
    const template = templateById(id);
    const next = template ? templateSource(template) : designs.find((d) => d.id === id)?.source;
    if (next) use(next);
  }

  async function loadDesigns() {
    pick(picked);
    try {
      designs = designSources((await engine.styleGuides()).styleGuides);
    } catch (e) {
      note = `The saved styles could not be read: ${engineError(e)}`;
    }
  }

  async function loadPlaced(id: string) {
    const clip = session.timeline && findClipLocation(session.timeline, id)?.clip;
    if (clip?.kind !== 'media') {
      note = 'That clip is no longer on the timeline.';
      return;
    }
    try {
      const { html } = await engine.graphic(session.projectId, clip.mediaId);
      const read = readTitle(String(html));
      if (!read) {
        note = 'This graphic has no words to fill in. Ask the assistant to change it.';
        return;
      }
      const length = Math.round((clipEnd(clip) - clip.timelineIn) * 1000) / 1000;
      use(pageSource(read, clip.mediaId, length));
    } catch (e) {
      note = engineError(e);
    }
  }

  onMount(() => void (editing ? loadPlaced(editing) : loadDesigns()));
  onDestroy(() => stop.abort());

  /** Where the title is, or would go: its clip's start, else the playhead. */
  function start(): number {
    const clip =
      editing && session.timeline ? findClipLocation(session.timeline, editing)?.clip : null;
    return clip ? clip.timelineIn : session.playhead;
  }

  async function draw(preview: boolean) {
    if (!source || busy) return;
    failed = null;
    drawn = null;
    const at = start();
    const length = seconds;
    if (editing && !preview) {
      const base = await controller.ensureTimeline();
      const room = base && titleRoom(base, editing);
      if (room === null) return void (failed = 'That clip is no longer on the timeline.');
      if (length > room + EPSILON) {
        const free = Math.floor(room * 10) / 10;
        return void (failed = `There is room for ${free} s before the next clip on this track.`);
      }
    }
    busy = preview ? 'preview' : 'add';
    try {
      const request = titleRequest(source, values, look, length);
      if (preview) {
        const over = { pictures: true, checkTimes: [length / 2], checkAt: at };
        request.options = { ...request.options, ...over };
      }
      const result = await drawGraphic(engine, session.projectId, request, preview, stop.signal);
      if (!result) return;
      drawn = result;
      if (preview || result.missingFonts.length) return;
      if (!result.media) throw new Error('The engine drew the title but did not add it.');
      const spot = { at, seconds: length, clipId: editing };
      if (await applyTitle(session, controller, result.media, spot)) onclose();
    } catch (e) {
      if (!stop.signal.aborted) failed = engineError(e);
    } finally {
      busy = null;
    }
  }

  function useFont(family: string) {
    look = { ...look, font: family };
    drawn = null;
  }
</script>

<Modal title={editing ? 'Edit title' : 'Add title'} side {onclose}>
  <div class="flex flex-col gap-3">
    {#if !editing}
      <label>
        <span class="label">Template</span>
        <select class="select" value={picked} onchange={(e) => pick(e.currentTarget.value)}>
          <optgroup label="Built in">
            {#each TITLE_TEMPLATES as template (template.id)}
              <option value={template.id}>{template.name}</option>
            {/each}
          </optgroup>
          {#if designs.length}
            <optgroup label="From your styles">
              {#each designs as design (design.id)}
                <option value={design.id}>{design.label}</option>
              {/each}
            </optgroup>
          {/if}
        </select>
      </label>
    {/if}
    {#if note}
      <p class="text-meta text-fg-2" role="status">{note}</p>
    {/if}
    {#if source}
      {#key source}
        <TitleFields {source} bind:values bind:look bind:seconds />
      {/key}
      {#if failed}
        <p class="text-meta text-danger-text" role="alert">{failed}</p>
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <button type="button" class="btn" disabled={!usable || !!busy} onclick={() => draw(true)}>
          Preview
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!usable || !!busy}
          onclick={() => draw(false)}
        >
          {editing ? 'Update title' : 'Add to timeline'}
        </button>
        {#if busy}
          <span class="flex items-center gap-2 text-meta text-fg-2" role="status">
            <Icon name="loader-circle" class="animate-spin" />
            Drawing the title
          </span>
        {/if}
      </div>
      {#if drawn}
        <TitleResult {drawn} onfont={source.template ? useFont : undefined} />
      {/if}
    {:else if !note}
      <p class="text-meta text-fg-2" role="status">Reading the title</p>
    {/if}
  </div>
</Modal>
