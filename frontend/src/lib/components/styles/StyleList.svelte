<!-- The saved styles and the shots kept in them. -->
<script lang="ts">
  import type { StyleGuideRecord } from '@scarlet/shared';
  import { engine } from '#lib/engine/client.js';
  import { savedShots } from '#lib/styles/styles.js';

  let { guides }: { guides: StyleGuideRecord[] } = $props();

  const shots = $derived(savedShots(guides));
</script>

<section class="mb-8" aria-labelledby="saved-styles-heading">
  <h2 id="saved-styles-heading" class="mb-3 text-title font-semibold">Saved styles</h2>
  {#if !guides.length}
    <p class="text-body text-fg-2">
      No styles yet. Save one from a study, or ask the assistant for one.
    </p>
  {:else}
    <ul class="card-grid">
      {#each guides as guide (guide.id)}
        <li class="rounded-card border border-line p-3">
          {#if guide.preview}
            <img
              class="mb-2 w-full rounded-control"
              src={engine.styleGuidePreviewUrl(guide.id, guide.preview.updatedAt)}
              alt="Preview of @{guide.name}"
              loading="lazy"
            />
          {/if}
          <p class="flex items-center gap-2">
            <span class="truncate font-medium">@{guide.name}</span>
            {#if guide.isDefault}<span class="chip">Default</span>{/if}
          </p>
          {#if guide.description}<p class="text-meta text-fg-2">{guide.description}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="mb-8" aria-labelledby="shots-heading">
  <h2 id="shots-heading" class="mb-3 text-title font-semibold">Saved shots</h2>
  {#if !shots.length}
    <p class="text-body text-fg-2">
      No saved shots yet. In a project, ask the assistant to keep the look of a moment you like.
    </p>
  {:else}
    <ul class="card-grid">
      {#each shots as { shot, guide } (`${guide.id}/${shot.id}`)}
        <li class="rounded-card border border-line p-3">
          {#if shot.pictureAssetId}
            <img
              class="mb-2 w-full rounded-control"
              src={engine.styleGuideAssetUrl(guide.id, shot.pictureAssetId)}
              alt={shot.name}
              loading="lazy"
            />
          {/if}
          <p class="truncate font-medium">{shot.name}</p>
          {#if shot.when}<p class="text-meta text-fg-2">{shot.when}</p>{/if}
          <p class="text-meta text-fg-3">
            In @{guide.name}, {shot.duration.toFixed(1)} s{shot.from?.projectName
              ? `, from ${shot.from.projectName}`
              : ''}
          </p>
        </li>
      {/each}
    </ul>
  {/if}
</section>
