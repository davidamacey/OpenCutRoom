<!--
  A file of the cut in the format asked for, made by the engine and downloaded here: presets, and the settings the
  chosen format takes under Advanced.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { Render } from '@scarlet/shared';
  import { EXPORT_EXTENSIONS } from '@scarlet/timeline';
  import Group from '#lib/components/inspector/Group.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { formatDate } from '#lib/format.js';
  import { blankForm, downloadName, exportRequest, offers, presetOf, PRESETS } from './options.js';
  import { RenderRun } from './renderRun.svelte.js';

  /** Finished exports kept within reach, newest first. */
  const RECENT = 5;

  let {
    projectId,
    version,
    name,
    duration,
    from = $bindable(),
    to = $bindable(),
  }: {
    projectId: string;
    version: string;
    name: string;
    /** Seconds. */
    duration: number;
    from: string;
    to: string;
  } = $props();

  // The range is the page's, which the captions take too.
  const form = $state(blankForm());
  const preset = $derived(presetOf(form.preset));
  const offered = $derived(offers(preset.format ?? 'h264'));
  let refused = $state<string | null>(null);
  const run = new RenderRun();
  onDestroy(() => run.stop());

  let finished = $state.raw<Render[]>([]);
  let listError = $state<string | null>(null);
  const earlier = $derived(finished.filter((r) => r.id !== run.render?.id).slice(0, RECENT));
  const done = $derived(run.render?.state === 'done');

  async function list() {
    try {
      const { renders } = await engine.renders(projectId, { kind: 'export' });
      finished = renders
        .filter((r) => r.state === 'done')
        .sort((a, b) => (b.createdAt ?? '').localeCompare(a.createdAt ?? ''));
      listError = null;
    } catch (e) {
      listError = `Earlier exports could not be listed. ${engineError(e)}`;
    }
  }
  $effect(() => {
    void done;
    untrack(() => void list());
  });

  const formatOf = (render: Render) => render.exportOptions?.format ?? 'h264';

  function start(e: SubmitEvent) {
    e.preventDefault();
    const made = exportRequest({ ...form, from, to }, version, duration);
    refused = made.ok ? null : made.message;
    if (made.ok) void run.start(projectId, made.body);
  }
</script>

{#snippet download(render: Render, label: string)}
  <a
    class="btn-sm self-start"
    href={engine.renderFileUrl(render.id)}
    download={downloadName(name, render.version, formatOf(render))}
  >
    <Icon name="download" size={14} />
    {label}
  </a>
{/snippet}

<section class="surface flex flex-col gap-3 p-4" aria-labelledby="custom-title">
  <h2 id="custom-title" class="text-title font-semibold">Download a file</h2>
  <form class="flex flex-col gap-3" onsubmit={start}>
    <label>
      <span class="label">Preset</span>
      <select class="select" bind:value={form.preset}>
        {#each PRESETS as option (option.id)}
          <option value={option.id}>{option.label}</option>
        {/each}
      </select>
    </label>
    <p class="text-meta text-fg-2">{preset.hint}</p>

    <Group title="Advanced">
      {#if offered.picture}
        <label>
          <span class="label">Height (pixels, an even number)</span>
          <input
            class="input"
            inputmode="numeric"
            placeholder="The video's own"
            bind:value={form.height}
          />
        </label>
      {/if}
      {#if offered.fps}
        <label>
          <span class="label">Frames a second</span>
          <input
            class="input"
            inputmode="decimal"
            placeholder="The engine decides"
            bind:value={form.fps}
          />
        </label>
      {/if}
      {#if offered.crf}
        <label>
          <span class="label">Constant quality (CRF, lower is better)</span>
          <input
            class="input"
            inputmode="numeric"
            placeholder="The engine decides"
            bind:value={form.crf}
          />
        </label>
      {/if}
      {#if offered.bitrate}
        <label>
          <span class="label">Or an average bitrate (kb/s)</span>
          <input
            class="input"
            inputmode="numeric"
            placeholder="The engine decides"
            bind:value={form.videoBitrateKbps}
          />
        </label>
      {/if}
      {#if offered.picture}
        <label class="flex items-center gap-2 text-body">
          <input type="checkbox" bind:checked={form.omitCaptions} />
          Leave the captions off the picture
        </label>
      {/if}
      <div class="grid grid-cols-2 gap-2">
        <label>
          <span class="label">From</span>
          <input class="input" placeholder="Start" bind:value={from} />
        </label>
        <label>
          <span class="label">To</span>
          <input class="input" placeholder="End" bind:value={to} />
        </label>
      </div>
    </Group>

    {#if refused}
      <p class="text-meta text-danger-text" role="alert">{refused}</p>
    {/if}
    <button type="submit" class="btn btn-primary self-start" aria-disabled={run.active}>
      <Icon name="download" /> Make {EXPORT_EXTENSIONS[preset.format ?? 'h264'].toUpperCase()} file
    </button>
  </form>

  {#if run.error}
    <ErrorState message={run.error} />
  {/if}
  {#if run.render}
    <div class="flex flex-col gap-2" aria-live="polite">
      {#if run.active}
        <div class="flex items-center gap-2">
          <span class="chip">{run.render.state === 'queued' ? 'Waiting to start' : 'Working'}</span>
          <button type="button" class="btn-sm ml-auto" onclick={() => run.cancel()}>
            <Icon name="x" size={14} /> Cancel
          </button>
        </div>
        <progress class="progress" value={run.render.progress} max="1" aria-label="Export progress"
        ></progress>
      {:else if done}
        <span class="chip chip-success self-start">Done</span>
        {@render download(run.render, 'Download')}
      {:else}
        <ErrorState message={run.render.error ?? 'The export was cancelled.'} />
      {/if}
    </div>
  {/if}

  {#if listError}
    <p class="text-meta text-danger-text" role="alert">{listError}</p>
  {/if}
  {#if earlier.length}
    <h3 class="label mb-0">Earlier exports</h3>
    <ul class="flex flex-col gap-1">
      {#each earlier as render (render.id)}
        <li class="flex">
          {@render download(
            render,
            `${EXPORT_EXTENSIONS[formatOf(render)].toUpperCase()}${render.createdAt ? `, ${formatDate(render.createdAt)}` : ''}`
          )}
        </li>
      {/each}
    </ul>
  {/if}
  <p class="text-meta text-fg-3">Chapter markers on the timeline become chapters in the file.</p>
</section>
