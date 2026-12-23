<script lang="ts">
  import { page } from '$app/state';
  import GeneratePage from '#lib/components/gen/GeneratePage.svelte';
</script>

{#key page.url.pathname + page.url.search}
  <GeneratePage
    projectId={page.params.id ?? ''}
    clipId={page.url.searchParams.get('clip')}
    time={Number(page.url.searchParams.get('t')) || 0}
  />
{/key}
