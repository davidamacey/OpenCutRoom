<!-- The project's media: what each file is, how far its preparation is, and a way to add more. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import AddFromLibraryDialog from '#lib/components/suite/AddFromLibraryDialog.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { plural } from '#lib/format.js';
  import { MediaLibrary } from '#lib/media/library.svelte.js';
  import { Pulls } from '#lib/media/pulls.svelte.js';
  import { foldersOf, inFolder } from '#lib/media/view.js';
  import FolderBar from './FolderBar.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import MediaDetailsDialog from './MediaDetailsDialog.svelte';
  import MediaRow from './MediaRow.svelte';
  import RemovedMedia from './RemovedMedia.svelte';

  const session = editorSession();
  const library = new MediaLibrary(session.projectId);
  const pulls = new Pulls(() => void library.refresh());
  let adding = $state(false);
  let browsing = $state(false);
  let folder = $state<string | null>(null);
  let detailId = $state<string | null>(null);

  $effect(() => untrack(() => library.start()));
  $effect(() => () => pulls.stop());

  const folders = $derived(foldersOf(session.project?.mediaFolders ?? [], library.items));
  const shown = $derived(
    folder === null ? library.items : library.items.filter((m) => inFolder(m, folder!))
  );
  const emptyFolder = $derived(
    folder !== null && !shown.length && !folders.some((f) => f.startsWith(`${folder}/`))
  );
  const detail = $derived(library.items.find((m) => m.id === detailId));

  function setAside() {
    if (!detail) return;
    if (session.sourceMediaId === detail.id) session.sourceMediaId = null;
    void library.setAside(detail);
    detailId = null;
  }
</script>

<section aria-label="Media" class="flex flex-col gap-2 p-2">
  <div class="flex items-center justify-between gap-2">
    <h2 class="text-body font-semibold">Media</h2>
    <div class="flex gap-1">
      <button type="button" class="btn-sm btn-ghost" onclick={() => (browsing = true)}>
        <Icon name="library" size={14} /> Library
      </button>
      <button type="button" class="btn-sm" onclick={() => (adding = true)}>
        <Icon name="plus" size={14} /> Add
      </button>
    </div>
  </div>
  {#if library.error}
    <ErrorState message={library.error} onretry={() => library.refresh()} />
  {/if}
  <FolderBar
    {folders}
    value={folder}
    empty={emptyFolder}
    onselect={(f) => (folder = f)}
    onfolder={(action, path) => library.folder(action, path)}
  />
  <ul class="flex flex-col gap-1">
    {#each shown as asset (asset.id)}
      <MediaRow {asset} ondetails={() => (detailId = asset.id)} />
    {/each}
    {#each library.pending as name, i (i)}
      <li class="flex items-center gap-2 p-1 text-meta text-fg-2">
        <Icon name="loader-circle" class="animate-spin" />
        <span class="min-w-0 truncate">Adding {name}</span>
      </li>
    {/each}
    {#if pulls.active}
      <li class="flex items-center gap-2 p-1 text-meta text-fg-2" role="status">
        <Icon name="loader-circle" class="animate-spin" />
        Adding from the library
      </li>
    {/if}
  </ul>
  {#if library.loaded && !library.items.length && !library.pending.length}
    <p class="text-meta text-fg-3">No media yet. Add footage from the server or upload it.</p>
  {:else if library.items.length}
    <p class="text-caption text-fg-3">{plural(shown.length, 'file')}</p>
  {/if}
  <RemovedMedia files={library.removed} onrestore={(id) => void library.restore(id)} />
</section>

{#if adding}
  <ImportDialog {library} onclose={() => (adding = false)} />
{/if}
{#if browsing}
  <AddFromLibraryDialog
    projectId={session.projectId}
    onclose={() => (browsing = false)}
    onqueued={(job) => void pulls.follow(job)}
  />
{/if}
{#if detail}
  <MediaDetailsDialog
    asset={detail}
    {folders}
    onclose={() => (detailId = null)}
    onmove={(f) => void library.move(detail, f)}
    onsetaside={setAside}
  />
{/if}
