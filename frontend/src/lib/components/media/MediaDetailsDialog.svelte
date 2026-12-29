<!-- One file: its rating, keywords and facts, the folder it is in, and setting it aside. -->
<script lang="ts">
  import type { MediaAsset } from '@scarlet/timeline';
  import type { Marks, MediaFactsItem } from '#lib/api/generated/types.gen.js';
  import Modal from '#lib/components/Modal.svelte';
  import { is360 } from '#lib/inspector/sphere.js';
  import MediaMarks from './MediaMarks.svelte';

  let {
    asset,
    facts,
    folders,
    onclose,
    onmove,
    onsetaside,
    onmark,
  }: {
    asset: MediaAsset;
    /** Missing until the facts are read, or when they could not be. */
    facts?: MediaFactsItem;
    folders: string[];
    onclose: () => void;
    onmove: (folder: string | null) => void;
    onsetaside: () => void;
    onmark: (marks: Marks) => void;
  } = $props();
</script>

<Modal title={asset.name} {onclose}>
  <div class="flex flex-col gap-3">
    {#if is360(asset)}
      <p class="text-meta">
        <span class="chip">360°</span> Choose where a clip of it looks under Clip, then Picture.
      </p>
    {/if}
    {#if facts}
      <MediaMarks {facts} {onmark} />
    {:else}
      <p class="text-meta text-fg-3">
        Rating, keywords and facts are not here yet. Close this and try again shortly.
      </p>
    {/if}
    {#if asset.facts}
      <!-- Holds a sound's licence and the credit line its closing card needs. -->
      <div>
        <span class="label">Kept with the file</span>
        <p class="text-body break-words select-all">{asset.facts}</p>
      </div>
    {/if}
    <label class="block">
      <span class="label">In folder</span>
      <select
        class="select"
        value={asset.folder ?? ''}
        onchange={(e) => onmove(e.currentTarget.value || null)}
      >
        <option value="">No folder</option>
        {#each folders as folder (folder)}
          <option value={folder}>{folder}</option>
        {/each}
      </select>
    </label>
    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3">
      <p class="text-meta text-fg-3">A file set aside stays on disk and can be restored.</p>
      <button type="button" class="btn" onclick={onsetaside}>Set aside</button>
    </div>
  </div>
</Modal>
