<!--
  `/open?asset=&t=&end=[&library=]`: the deep link from the suite. An item already in a project opens there; one
  that is not is shown first, and a project is made only when the button is pressed, so that following a link
  writes nothing.
-->
<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { engineError } from '#lib/engine/client.js';
  import { formatDate, formatTime } from '#lib/format.js';
  import { suite, thumbnailUrl } from '#lib/suite/api.js';
  import { createFromLibrary } from '#lib/suite/create.js';
  import {
    openPullRequest,
    parseOpenLink,
    projectAddress,
    type OpenLink,
  } from '#lib/suite/pick.js';
  import type { ItemDetail } from '#lib/suite/types.js';

  const link = $derived(parseOpenLink(page.url.searchParams));

  let found = $state<{ library: string; detail: ItemDetail } | null>(null);
  let failure = $state<string | null>(null);
  let creating = $state(false);
  let attempt = $state(0);

  $effect(() => {
    void attempt;
    const current = link;
    found = null;
    failure = null;
    if (!current) return;
    let stale = false;
    resolve(current).then(
      (result) => {
        if (stale) return;
        if (typeof result === 'string') void goto(result, { replaceState: true });
        else found = result;
      },
      (error) => {
        if (!stale) failure = engineError(error);
      }
    );
    return () => {
      stale = true;
    };
  });

  /** The address of the project that has the item, or the item itself to offer a new project. */
  async function resolve(
    current: OpenLink
  ): Promise<string | { library: string; detail: ItemDetail }> {
    const [existing] = (await suite.links(current.asset, current.library)).items;
    if (existing) return projectAddress(existing.project_id, existing.media_id, current);
    const library = current.library ?? (await suite.libraries()).items[0]?.id;
    if (!library) throw new Error('The OpenProcessor key sees no photo library.');
    return { library, detail: await suite.item(library, current.asset) };
  }

  async function create() {
    if (!link || !found || creating) return;
    creating = true;
    failure = null;
    const name = found.detail.file_name.replace(/\.[^.]*$/, '');
    try {
      const project = await createFromLibrary(name, openPullRequest(found.library, link));
      await goto(`/p/${encodeURIComponent(project)}`);
    } catch (error) {
      failure = engineError(error);
    } finally {
      creating = false;
    }
  }
</script>

<PageShell title="Open from the library">
  <PageHeader title="Open from the library" />
  {#if !link}
    <EmptyState
      title="Nothing to open"
      description="The link names no library item."
      icon="link-2"
    />
  {:else}
    {#if failure}
      <div class="mb-3">
        <ErrorState message={failure} onretry={found ? undefined : () => (attempt += 1)} />
      </div>
    {/if}
    {#if found}
      <article class="surface flex max-w-xl flex-col gap-3 p-4">
        <img
          src={thumbnailUrl(found.library, found.detail.image_id)}
          alt={found.detail.caption ?? found.detail.file_name}
          class="max-h-80 w-full rounded-control object-contain"
        />
        <div>
          <h2 class="text-title font-semibold break-words">{found.detail.file_name}</h2>
          <p class="text-body text-fg-2">
            {[
              found.detail.taken_local ? formatDate(found.detail.taken_local) : null,
              found.detail.place,
              found.detail.people.join(', '),
              link.t !== null ? `from ${formatTime(link.t)}` : null,
            ]
              .filter(Boolean)
              .join(' / ')}
          </p>
        </div>
        <button
          type="button"
          class="btn btn-primary self-start"
          disabled={creating}
          onclick={create}
        >
          {creating ? 'Creating' : 'Open in a new project'}
        </button>
      </article>
    {:else if !failure}
      <Skeleton count={1} height="h-64" />
    {/if}
  {/if}
</PageShell>
