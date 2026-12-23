<!--
  "From album" on the projects page. Closing it drops the selection.
  `oncreated` is called once the project exists and the copy job is queued.
-->
<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import FromAlbum from './FromAlbum.svelte';

  let {
    open,
    onclose,
    oncreated,
  }: {
    open: boolean;
    onclose: () => void;
    oncreated: (projectId: string) => void;
  } = $props();
</script>

{#if open}
  <Modal title="New project from the library" wide {onclose}>
    <FromAlbum {oncreated} />
  </Modal>
{/if}
