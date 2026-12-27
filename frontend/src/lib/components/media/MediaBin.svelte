<!-- The project's media: what each file is, how far its preparation is, and a way to add more. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import SoundLibraryDialog from '#lib/components/sounds/SoundLibraryDialog.svelte';
  import AddFromLibraryDialog from '#lib/components/suite/AddFromLibraryDialog.svelte';
  import SendToLibrary from '#lib/components/suite/SendToLibrary.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { plural } from '#lib/format.js';
  import { MediaFacts } from '#lib/media/facts.svelte.js';
  import { MediaLibrary } from '#lib/media/library.svelte.js';
  import { Pulls } from '#lib/media/pulls.svelte.js';
  import { ALL_MEDIA, foldersOf, inFolder, viewMedia, type MediaView } from '#lib/media/view.js';
  import FolderBar from './FolderBar.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import MediaDetailsDialog from './MediaDetailsDialog.svelte';
  import MediaFilters from './MediaFilters.svelte';
  import MediaRow from './MediaRow.svelte';
  import RemovedMedia from './RemovedMedia.svelte';

  const session = editorSession();
  const library = new MediaLibrary(session.projectId);
  const facts = new MediaFacts(session.projectId);
  const pulls = new Pulls(() => {
    void library.refresh();
    void facts.load();
  });
  let adding = $state(false);
  let browsing = $state(false);
  let findingSounds = $state(false);
  let view = $state.raw<MediaView>(ALL_MEDIA);
  let detailId = $state<string | null>(null);

  $effect(() => untrack(() => library.start()));
  $effect(() => () => {
    pulls.stop();
    facts.stop();
  });
  // A file that joins or leaves changes what there is to know.
  $effect(() => {
    void library.items.length;
    untrack(() => void facts.load());
  });

  const folders = $derived(foldersOf(session.project?.mediaFolders ?? [], library.items));
  const folder = $derived(view.folder);
  const shown = $derived(viewMedia(library.items, facts.byId, view));
  const keywords = $derived(
    [...new Set([...facts.byId.values()].flatMap((f) => f.keywords))].sort()
  );
  const emptyFolder = $derived(
    folder !== null &&
      !library.items.some((m) => inFolder(m, folder)) &&
      !folders.some((f) => f.startsWith(`${folder}/`))
  );
  const detail = $derived(library.items.find((m) => m.id === detailId));

  const change = (next: Partial<MediaView>) => (view = { ...view, ...next });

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
    <button type="button" class="btn-sm" onclick={() => (adding = true)}>
      <Icon name="plus" size={14} /> Add
    </button>
  </div>
  <!-- Where to find something that is not on this computer yet. -->
  <div class="flex flex-wrap gap-1">
    <button type="button" class="btn-sm btn-ghost" onclick={() => (browsing = true)}>
      <Icon name="library" size={14} /> Library
    </button>
    <button type="button" class="btn-sm btn-ghost" onclick={() => (findingSounds = true)}>
      <Icon name="audio-lines" size={14} /> Sounds
    </button>
  </div>
  {#if library.error}
    <ErrorState message={library.error} onretry={() => library.refresh()} />
  {/if}
  <FolderBar
    {folders}
    value={folder}
    empty={emptyFolder}
    onselect={(f) => change({ folder: f })}
    onfolder={(action, path) => library.folder(action, path)}
  />
  <MediaFilters {view} {keywords} onchange={change} />
  {#if facts.error}
    <p class="text-caption text-fg-3">Ratings and facts could not be read: {facts.error}</p>
  {/if}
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
    <p class="text-caption text-fg-3" role="status">
      {shown.length === library.items.length
        ? plural(shown.length, 'file')
        : `${shown.length} of ${plural(library.items.length, 'file')}`}
    </p>
  {/if}
  <SendToLibrary projectId={session.projectId} media={library.items} />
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
{#if findingSounds}
  <SoundLibraryDialog onclose={() => (findingSounds = false)} />
{/if}
{#if detail}
  <MediaDetailsDialog
    asset={detail}
    facts={facts.byId.get(detail.id)}
    {folders}
    onclose={() => (detailId = null)}
    onmove={(f) => void library.move(detail, f)}
    onsetaside={setAside}
    onmark={(marks) => void facts.mark(detail.id, marks)}
  />
{/if}
