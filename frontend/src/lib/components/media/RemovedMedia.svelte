<!-- Files set aside, each with a way back. -->
<script lang="ts">
  import { plural } from '#lib/format.js';

  let {
    files,
    onrestore,
  }: {
    files: { id: string; name: string }[];
    onrestore: (id: string) => void;
  } = $props();
</script>

{#if files.length}
  <details>
    <summary class="cursor-pointer text-meta text-fg-2">
      {plural(files.length, 'file')} set aside
    </summary>
    <ul class="flex flex-col gap-1 pt-1">
      {#each files as file (file.id)}
        <li class="flex items-center gap-2 text-meta">
          <bdi class="min-w-0 flex-1 truncate">{file.name}</bdi>
          <button type="button" class="btn-sm btn-ghost" onclick={() => onrestore(file.id)}>
            Restore
          </button>
        </li>
      {/each}
    </ul>
  </details>
{/if}
