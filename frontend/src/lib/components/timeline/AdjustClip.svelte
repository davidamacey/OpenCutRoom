<!-- Adds an adjustment clip over the marked range, the selected pictures or the next few seconds, and selects it. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { toast } from '#lib/stores/toast.svelte.js';
  import { adjustOps, adjustSpan } from '#lib/timeline/adjust.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';

  let { controller }: { controller: TimelineController } = $props();

  async function add() {
    const { base, fps, session } = controller;
    if (!base) return;
    const { range, selectedClipIds: selected, playhead } = session;
    const span = adjustSpan(base, { range, selected, playhead, fps });
    if (!span) {
      toast.info('There is no picture there to adjust. Move the playhead over one.');
      return;
    }
    const { ops, clipId } = adjustOps(base, span);
    const saved = controller.edit(ops, 'Add an adjustment clip');
    // The inspector shows its look at once.
    if (saved) controller.select(clipId);
    await saved;
  }
</script>

<button
  type="button"
  class="btn-sm"
  title="Add a clip whose colour and effects are drawn over every picture under it: over the marked range, the selected clips or the next few seconds"
  disabled={!controller.base}
  onclick={() => void add()}
>
  <Icon name="layers" /> Adjustment
</button>
