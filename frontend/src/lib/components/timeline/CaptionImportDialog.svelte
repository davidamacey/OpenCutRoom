<!-- Shown when an SRT file is imported over captions: replace them, or add to them. -->
<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import { plural } from '#lib/format.js';
  import type { CaptionImport } from '#lib/timeline/captionImport.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';

  let { controller, waiting }: { controller: TimelineController; waiting: CaptionImport } =
    $props();

  const cancel = () => (controller.captionImport = null);
</script>

<Modal title="Import captions" onclose={cancel}>
  <p class="text-body text-fg-2">
    The timeline has {plural(waiting.existing, 'caption')}, and this file has {waiting.cues.length}.
    Replace the ones there are, or add these to them?
  </p>
  <div class="mt-4 flex flex-wrap justify-end gap-2">
    <button type="button" class="btn" onclick={cancel}>Cancel</button>
    <button type="button" class="btn" onclick={() => void controller.finishCaptionImport(false)}>
      Add
    </button>
    <button
      type="button"
      class="btn btn-primary"
      onclick={() => void controller.finishCaptionImport(true)}
    >
      Replace
    </button>
  </div>
</Modal>
