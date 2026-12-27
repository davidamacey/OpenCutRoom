<!-- Which saved style a project works in. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { ProjectSummary, StyleGuideRecord } from '@scarlet/shared';
  import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { projectStyle, projectStyleText, type ProjectStyle } from '#lib/styles/styles.js';
  import { clearProjectStyle } from '#lib/styles/api.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  let { guides }: { guides: StyleGuideRecord[] } = $props();

  let projects = $state.raw<ProjectSummary[]>([]);
  let projectId = $state('');
  let current = $state.raw<{ for: string; style: ProjectStyle } | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  /** A pick that would replace a guide written some other way, waiting for a yes. */
  let replacing = $state<string | null>(null);

  const style = $derived(current?.for === projectId ? current.style : null);

  async function loadProjects() {
    try {
      projects = (await engine.projects()).projects;
      error = null;
    } catch (e) {
      error = engineError(e);
    }
  }

  async function read(id: string) {
    current = null;
    error = null;
    if (!id) return;
    try {
      const { project } = await engine.project(id);
      // The editor may have chosen another project while this one was read.
      if (id === projectId) {
        current = { for: id, style: projectStyle(project.styleGuide, guides) };
      }
    } catch (e) {
      if (id === projectId) error = engineError(e);
    }
  }

  async function apply(guideId: string) {
    replacing = null;
    const id = projectId;
    const guide = guides.find((g) => g.id === guideId);
    busy = true;
    try {
      if (guide) {
        await engine.saveStyleGuide(id, { name: guide.name, text: projectStyleText(guide) });
        toast.success(`The project now uses @${guide.name}.`);
      } else {
        await clearProjectStyle(id);
        toast.success('The project has no style of its own now.');
      }
    } catch (e) {
      toast.error(engineError(e));
    } finally {
      busy = false;
      await read(id);
    }
  }

  function pick(select: HTMLSelectElement) {
    const guideId = select.value;
    if (style?.other) {
      replacing = guideId;
      select.value = '';
    } else {
      void apply(guideId);
    }
  }

  onMount(loadProjects);
</script>

<section class="mb-8 max-w-2xl" aria-labelledby="project-style-heading">
  <h2 id="project-style-heading" class="mb-3 text-title font-semibold">A project's style</h2>
  {#if error}
    <ErrorState message={error} onretry={projectId ? () => read(projectId) : loadProjects} />
  {/if}
  <div class="flex flex-wrap gap-2">
    <label class="flex min-w-0 flex-1 flex-col gap-1">
      <span class="label">Project</span>
      <select class="select" bind:value={projectId} onchange={() => void read(projectId)}>
        <option value="">Choose a project</option>
        {#each projects as project (project.id)}
          <option value={project.id}>{project.name}</option>
        {/each}
      </select>
    </label>
    {#if style}
      <label class="flex min-w-0 flex-1 flex-col gap-1">
        <span class="label">Style</span>
        <select
          class="select"
          value={style.guideId}
          disabled={busy}
          onchange={(e) => pick(e.currentTarget)}
        >
          <option value="">{style.other ? `Its own: ${style.other}` : 'No style picked'}</option>
          {#each guides as guide (guide.id)}
            <option value={guide.id}>@{guide.name}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>
  <p class="mt-2 text-meta text-fg-3">
    The assistant follows the picked style in every request on that project. With none, it uses the
    default style if there is one.
  </p>
</section>

{#if replacing !== null}
  <ConfirmDialog
    title="Replace the project's style guide"
    message="This project has a style guide of its own. Picking a saved style removes it."
    items={style?.other ? [style.other] : []}
    confirmLabel="Replace"
    onconfirm={() => void apply(replacing!)}
    oncancel={() => (replacing = null)}
  />
{/if}
