<!-- One project in the list: a frame of it, its length and what waits for the editor. -->
<script lang="ts">
  import type { ProjectSummary } from '@scarlet/shared';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { engine } from '#lib/engine/client.js';
  import { formatDate, formatTime } from '#lib/format.js';

  let { project, ondelete }: { project: ProjectSummary; ondelete: () => void } = $props();
</script>

<article class="surface flex flex-col overflow-hidden">
  <a href="/p/{project.id}" class="flex flex-col hover:bg-surface-2">
    <span class="flex aspect-video items-center justify-center bg-surface-3">
      {#if project.poster}
        <img
          src={engine.frameUrl(project.poster.mediaId, project.poster.time, 480)}
          alt=""
          loading="lazy"
          class="size-full object-cover"
        />
      {:else}
        <Icon name="square-dashed" size={28} class="text-fg-3" />
      {/if}
    </span>
    <span class="truncate px-3 pt-2 text-title font-semibold">{project.name}</span>
  </a>
  <div class="flex items-center gap-2 px-3 pt-1 pb-2 text-meta text-fg-2">
    {#if project.duration}
      <span class="tabular-nums">{formatTime(project.duration)}</span>
    {/if}
    {#if project.updatedAt}
      <span class="truncate">{formatDate(project.updatedAt)}</span>
    {/if}
    {#if project.pendingChanges}
      <span class="chip chip-warn">{project.pendingChanges} to review</span>
    {/if}
    <button
      type="button"
      class="btn-sm btn-ghost btn-icon ml-auto"
      aria-label="Delete {project.name}"
      onclick={ondelete}
    >
      <Icon name="trash-2" size={14} />
    </button>
  </div>
</article>
