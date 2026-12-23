<script lang="ts">
  import { page } from '$app/state';
  import { timelineDuration, type Project, type Timeline } from '@scarlet/timeline';
  import CaptionLinks from '#lib/components/export/CaptionLinks.svelte';
  import CustomExport from '#lib/components/export/CustomExport.svelte';
  import FilmExport from '#lib/components/export/FilmExport.svelte';
  import HandoffExport from '#lib/components/export/HandoffExport.svelte';
  import Interchange from '#lib/components/export/Interchange.svelte';
  import { timesFrom } from '#lib/components/export/options.js';
  import StillExport from '#lib/components/export/StillExport.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import ErrorState from '#lib/components/ui/ErrorState.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
  import Skeleton from '#lib/components/ui/Skeleton.svelte';
  import { engine, engineError } from '#lib/engine/client.js';
  import { MAIN_MIX, mixLabel } from '#lib/mixes/mixes.js';

  const projectId = $derived(page.params.id ?? '');
  // The editor's playhead and marks, carried in the address.
  const times = $derived(timesFrom(page.url.searchParams));
  // The range starts as those marks and can be changed under Download a file; the captions follow it.
  let from = $derived(times.from);
  let to = $derived(times.to);

  async function load(id: string) {
    const workspace = await engine.workspace(id);
    return {
      project: workspace.project as Project,
      timeline: workspace.timeline as Timeline | null,
    };
  }

  let attempt = $state(0);
  const loading = $derived.by(() => {
    void attempt;
    return load(projectId);
  });
</script>

<PageShell title="Export">
  <PageHeader title="Export" description="The current version of the mix open in the editor.">
    {#snippet actions()}
      <a class="btn" href="/p/{projectId}"><Icon name="arrow-left" /> Back to the editor</a>
    {/snippet}
  </PageHeader>

  {#await loading}
    <Skeleton />
  {:then { project, timeline }}
    {#if timeline && timeline.tracks.some((track) => track.clips.length > 0)}
      {const mix = $derived(project.branch ?? MAIN_MIX)}
      <p class="mb-3 text-body break-words text-fg-2">
        {project.name}: the {mixLabel({ name: mix })} mix,
        {project.settings.aspect ?? `${project.settings.width}x${project.settings.height}`}. Switch
        mixes in the editor to export another.
      </p>
      {#key projectId}
        <div class="card-grid items-start">
          <FilmExport {projectId} version={timeline.version} />
          <CustomExport
            {projectId}
            version={timeline.version}
            name={project.name}
            duration={timelineDuration(timeline)}
            bind:from
            bind:to
          />
          <StillExport
            {projectId}
            version={timeline.version}
            name={project.name}
            fps={project.settings.fps}
            duration={timelineDuration(timeline)}
            at={times.at}
          />
          <HandoffExport {projectId} version={timeline.version} {mix} />
          <Interchange {projectId} version={timeline.version} {mix} />
          <CaptionLinks
            {projectId}
            version={timeline.version}
            {timeline}
            fps={project.settings.fps}
            duration={timelineDuration(timeline)}
            {from}
            {to}
          />
        </div>
      {/key}
    {:else}
      <EmptyState title="Nothing to export yet" description="Add footage to the timeline first." />
    {/if}
  {:catch error}
    <ErrorState message={engineError(error)} onretry={() => (attempt += 1)} />
  {/await}
</PageShell>
