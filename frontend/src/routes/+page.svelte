<!--
  The projects: newest first, a video made from a sentence, a new one, one from the library, Scarlet's sample, and
  delete to the engine's Trash.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import type { ProjectSummary } from '@scarlet/shared';
  import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
  import MakeVideo from '#lib/components/projects/MakeVideo.svelte';
  import NewProjectDialog from '#lib/components/projects/NewProjectDialog.svelte';
  import ProjectCard from '#lib/components/projects/ProjectCard.svelte';
  import FromAlbumDialog from '#lib/components/suite/FromAlbumDialog.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  let projects = $state.raw<ProjectSummary[] | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let naming = $state(false);
  let fromAlbum = $state(false);
  let deleting = $state.raw<ProjectSummary | null>(null);

  async function load() {
    try {
      const list = (await engine.projects()).projects;
      projects = list.toSorted((a, b) => (b.updatedAt ?? '').localeCompare(a.updatedAt ?? ''));
      error = null;
    } catch (e) {
      error = engineError(e);
    }
  }

  async function open(make: () => Promise<{ project: { id: string } }>) {
    busy = true;
    try {
      const { project } = await make();
      await goto(`/p/${project.id}`);
    } catch (e) {
      toast.error(engineError(e));
    } finally {
      busy = false;
    }
  }

  async function remove(project: ProjectSummary) {
    deleting = null;
    try {
      await engine.deleteProject(project.id);
      toast.success(`${project.name} moved to the Trash.`);
    } catch (e) {
      toast.error(engineError(e));
    }
    await load();
  }

  const sample = () => open(() => engine.createSampleProject());

  onMount(load);
</script>

<PageShell title="Projects">
  <PageHeader title="Projects" description="Your edits, newest first.">
    {#snippet actions()}
      <button type="button" class="btn" disabled={busy} onclick={sample}>Sample project</button>
      <button type="button" class="btn" onclick={() => (fromAlbum = true)}>
        <Icon name="library" /> From album
      </button>
      <button type="button" class="btn btn-primary" onclick={() => (naming = true)}>
        <Icon name="plus" /> New project
      </button>
    {/snippet}
  </PageHeader>

  <MakeVideo onproject={() => void load()} />

  {#if error}
    <ErrorState message={error} onretry={load} />
  {/if}
  {#if projects === null}
    {#if !error}<Skeleton />{/if}
  {:else if projects.length}
    <div class="card-grid">
      {#each projects as project (project.id)}
        <ProjectCard {project} ondelete={() => (deleting = project)} />
      {/each}
    </div>
  {:else}
    <EmptyState title="No projects yet" description="Make one, or try Scarlet's sample footage.">
      {#snippet action()}
        <button type="button" class="btn" disabled={busy} onclick={sample}>Sample project</button>
      {/snippet}
    </EmptyState>
  {/if}
</PageShell>

{#if naming}
  <NewProjectDialog
    {busy}
    oncreate={(name) => open(() => engine.createProject({ name }))}
    onclose={() => (naming = false)}
  />
{/if}
<FromAlbumDialog
  open={fromAlbum}
  onclose={() => (fromAlbum = false)}
  oncreated={(id) => {
    fromAlbum = false;
    void goto(`/p/${encodeURIComponent(id)}`);
  }}
/>
{#if deleting}
  <ConfirmDialog
    title="Delete project"
    message="It moves to the engine's Trash. Imported originals on the server are not touched."
    items={[deleting.name]}
    onconfirm={() => deleting && remove(deleting)}
    oncancel={() => (deleting = null)}
  />
{/if}
