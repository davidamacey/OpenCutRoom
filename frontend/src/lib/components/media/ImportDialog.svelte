<!--
  Add footage: pick files that are already on the server (imported where they lie), or upload from this computer.
-->
<script lang="ts">
  import { errorMessage } from '#lib/api/http.js';
  import { untrack } from 'svelte';
  import Modal from '#lib/components/Modal.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import FilePicker from '#lib/components/ui/FilePicker.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatBytes } from '#lib/format.js';
  import { listFiles, type FileEntry } from '#lib/media/files.js';
  import type { MediaLibrary } from '#lib/media/library.svelte.js';
  import { toast } from '#lib/stores/toast.svelte.js';
  import FcpxmlImport from './FcpxmlImport.svelte';
  import OtioImport from './OtioImport.svelte';

  let { library, onclose }: { library: MediaLibrary; onclose: () => void } = $props();

  /** The folders opened, so Up goes back the way the editor came. */
  let trail = $state<{ name: string; path: string }[]>([]);
  const dir = $derived(trail.at(-1)?.path ?? '');
  let entries = $state.raw<FileEntry[]>([]);
  let cursor = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let asked = 0;

  async function load(folder: string, after?: string) {
    const request = ++asked;
    loading = true;
    error = null;
    try {
      const page = await listFiles(folder, after);
      if (request !== asked) return;
      entries = after ? [...entries, ...page.items] : page.items;
      cursor = page.next_cursor;
    } catch (e) {
      if (request !== asked) return;
      if (!after) entries = [];
      error = errorMessage(e);
    } finally {
      if (request === asked) loading = false;
    }
  }

  $effect(() => {
    const folder = dir;
    untrack(() => void load(folder));
  });

  function add(entry: FileEntry) {
    toast.info(`Adding ${entry.name}`);
    void library.importPath(entry.path, entry.name);
  }

  function upload(files: File[]) {
    if (!files.length) return;
    void library.upload(files);
    onclose();
  }
</script>

<Modal title="Add media" wide {onclose}>
  <FilePicker
    label="Upload from this computer"
    buttonLabel="Choose files"
    accept="video/*,audio/*,image/*"
    multiple
    onchange={upload}
  />

  <div class="mt-4 flex items-center gap-2">
    <h3 class="label mb-0 min-w-0 flex-1 truncate">
      On the server{trail.length ? `: ${trail.map((t) => t.name).join(' / ')}` : ''}
    </h3>
    <button
      type="button"
      class="btn-sm"
      disabled={!trail.length}
      onclick={() => (trail = trail.slice(0, -1))}
    >
      <Icon name="arrow-left" size={14} /> Up
    </button>
  </div>
  {#if error}
    <div class="mt-2"><ErrorState message={error} onretry={() => load(dir)} /></div>
  {/if}
  <ul class="mt-2 max-h-[45dvh] overflow-y-auto rounded-card border border-line">
    {#each entries as entry (entry.path)}
      <li class="flex items-center gap-2 border-b border-line px-2 py-1 last:border-b-0">
        {#if entry.kind === 'dir'}
          <button
            type="button"
            class="btn-sm btn-ghost min-w-0 flex-1 justify-start"
            onclick={() => (trail = [...trail, { name: entry.name, path: entry.path }])}
          >
            <Icon name="folder-open" size={14} />
            <span class="truncate">{entry.name}</span>
          </button>
        {:else}
          <span class="min-w-0 flex-1 truncate text-body">{entry.name}</span>
          {#if entry.size !== undefined}
            <span class="text-meta text-fg-3 tabular-nums">{formatBytes(entry.size)}</span>
          {/if}
          <button
            type="button"
            class="btn-sm"
            aria-label="Import {entry.name}"
            onclick={() => add(entry)}
          >
            Import
          </button>
        {/if}
      </li>
    {:else}
      {#if !loading && !error}
        <li class="px-2 py-3 text-center text-meta text-fg-3">This folder is empty.</li>
      {/if}
    {/each}
  </ul>
  <div class="mt-2 flex items-center justify-between gap-2">
    <p role="status" class="text-meta text-fg-3">{loading ? 'Loading' : ''}</p>
    {#if cursor}
      <button
        type="button"
        class="btn-sm"
        disabled={loading}
        onclick={() => load(dir, cursor ?? undefined)}
      >
        Show more
      </button>
    {/if}
  </div>

  <h3 class="label mt-4">A timeline from another editor</h3>
  <div class="flex flex-wrap items-start gap-2">
    <OtioImport projectId={library.projectId} onimported={onclose} />
    <FcpxmlImport projectId={library.projectId} onimported={onclose} />
  </div>
</Modal>
