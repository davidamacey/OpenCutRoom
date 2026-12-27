<!-- One file: the folder it is in, and setting it aside. -->
<script lang="ts">
  import type { MediaAsset } from '@scarlet/timeline';
  import Modal from '#lib/components/Modal.svelte';

  let {
    asset,
    folders,
    onclose,
    onmove,
    onsetaside,
  }: {
    asset: MediaAsset;
    folders: string[];
    onclose: () => void;
    onmove: (folder: string | null) => void;
    onsetaside: () => void;
  } = $props();
</script>

<Modal title={asset.name} {onclose}>
  <div class="flex flex-col gap-3">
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
