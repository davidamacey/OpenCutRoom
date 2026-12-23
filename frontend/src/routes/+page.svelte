<script lang="ts">
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import PageHeader from '#lib/components/ui/PageHeader.svelte';
  import PageShell from '#lib/components/ui/PageShell.svelte';
</script>

<PageShell title="Projects">
  <PageHeader title="Projects" description="Your edits, newest first." />
  <EmptyState
    title="No projects yet"
    description="Start one from a folder or an OpenProcessor album."
  />
</PageShell>
