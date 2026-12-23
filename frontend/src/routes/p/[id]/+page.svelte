<script lang="ts">
  import { page } from '$app/state';
  import Editor from '#lib/components/projects/Editor.svelte';
</script>

{#key page.params.id}
  <Editor projectId={page.params.id ?? ''} />
{/key}
