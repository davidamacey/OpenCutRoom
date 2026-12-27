<!-- The editor header's way to a new title. -->
<script lang="ts">
  import TitleDialog from './TitleDialog.svelte';

  let open = $state(false);
</script>

<button type="button" class="btn-sm btn-ghost" onclick={() => (open = true)}>Add title</button>
{#if open}
  <TitleDialog onclose={() => (open = false)} />
{/if}
