<!-- Makes one clip of the selected ones, or opens and takes apart the compound clip selected. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { compoundOn } from '#lib/timeline/compound.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { keyHint } from '#lib/timeline/keyboard.js';

  let { controller }: { controller: TimelineController } = $props();

  const selected = $derived(controller.session.selectedClipIds);
  const picked = $derived(selected.some((id) => compoundOn(controller.base, id)));
</script>

<button
  type="button"
  class="btn-sm"
  title="Put the selected clips in one clip that plays as they do, to move, trim and grade as one ({keyHint(
    'makeCompound'
  )})"
  disabled={!selected.length}
  onclick={() => void controller.run('makeCompound')}
>
  <Icon name="combine" /> Compound
</button>
{#if picked}
  <button
    type="button"
    class="btn-sm"
    title="Show and edit what is inside the compound clip ({keyHint('openCompound')})"
    onclick={() => void controller.run('openCompound')}
  >
    Open
  </button>
  <button
    type="button"
    class="btn-sm"
    title="Put the clips inside back on the timeline ({keyHint('breakCompound')})"
    onclick={() => void controller.run('breakCompound')}
  >
    Take apart
  </button>
{/if}
