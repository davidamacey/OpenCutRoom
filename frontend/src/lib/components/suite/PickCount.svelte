<!-- How many items are picked, and a way to put them all back. A memory is picked whole, so it has no count. -->
<script lang="ts">
  import { plural } from '#lib/format.js';
  import type { LibrarySelection } from '#lib/suite/selection.svelte.js';

  let { selection }: { selection: LibrarySelection } = $props();
</script>

{#if !selection.fromMemory}
  <span class="text-meta text-fg-2" role="status">
    {plural(selection.picked.size, 'item')} picked
  </span>
  {#if selection.picked.size}
    <button type="button" class="btn btn-ghost" onclick={() => selection.picked.clear()}>
      Clear
    </button>
  {/if}
{/if}
