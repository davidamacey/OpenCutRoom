<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';

  let {
    busy,
    oncreate,
    onclose,
  }: { busy: boolean; oncreate: (name: string) => void; onclose: () => void } = $props();

  const uid = $props.id();
  let name = $state('');
</script>

<Modal title="New project" {onclose}>
  <form
    class="flex flex-col gap-3"
    onsubmit={(e) => {
      e.preventDefault();
      if (name.trim()) oncreate(name.trim());
    }}
  >
    <div>
      <label class="label" for="{uid}-name">Name</label>
      <input id="{uid}-name" class="input" maxlength="200" required bind:value={name} />
    </div>
    <div class="flex justify-end gap-2">
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={busy || !name.trim()}>Create</button>
    </div>
  </form>
</Modal>
