<!-- Styles: learn one from reference videos, pick one per project, and see what is saved. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { StyleGuideRecord } from '@scarlet/shared';
  import ProjectStyle from '#lib/components/styles/ProjectStyle.svelte';
  import StudyList from '#lib/components/styles/StudyList.svelte';
  import StyleList from '#lib/components/styles/StyleList.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { engine, engineError } from '#lib/engine/client.js';

  let guides = $state.raw<StyleGuideRecord[] | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    try {
      guides = (await engine.styleGuides()).styleGuides.toSorted((a, b) =>
        a.name.localeCompare(b.name)
      );
      error = null;
    } catch (e) {
      error = engineError(e);
    }
  }

  onMount(load);
</script>

<PageShell title="Styles">
  <PageHeader
    title="Styles"
    description="Teach the assistant a look and pacing from videos you like, and choose one for each project."
  />

  <StudyList onsaved={() => void load()} />

  {#if error}<ErrorState message={error} onretry={load} />{/if}
  {#if guides === null}
    {#if !error}<Skeleton />{/if}
  {:else}
    <ProjectStyle {guides} />
    <StyleList {guides} />
  {/if}
</PageShell>
