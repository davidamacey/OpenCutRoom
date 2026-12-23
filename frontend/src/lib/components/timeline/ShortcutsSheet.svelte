<!-- Every key the editor takes, read from the same tables that handle them. -->
<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import Kbd from '#lib/components/ui/Kbd.svelte';
  import { PLAYER_SHORTCUTS } from '#lib/player/keys.js';
  import { TIMELINE_SHORTCUTS, type Shortcut } from '#lib/timeline/keyboard.js';

  let { onclose }: { onclose: () => void } = $props();

  const GROUPS: { title: string; items: readonly Pick<Shortcut, 'keys' | 'label'>[] }[] = [
    { title: 'Playing', items: PLAYER_SHORTCUTS },
    ...(['Tools', 'Edit', 'Marks and placing', 'View'] as const).map((group) => ({
      title: group,
      items: TIMELINE_SHORTCUTS.filter((s) => s.group === group),
    })),
  ];
</script>

<Modal title="Keyboard shortcuts" wide {onclose}>
  <div class="grid gap-4 sm:grid-cols-2">
    {#each GROUPS as group (group.title)}
      <section aria-label={group.title}>
        <h3 class="mb-1 text-meta font-semibold text-fg-2">{group.title}</h3>
        <dl class="flex flex-col gap-1">
          {#each group.items as item (item.label)}
            <div class="flex items-baseline justify-between gap-3">
              <dt class="text-meta">{item.label}</dt>
              <dd class="flex shrink-0 gap-1">
                {#each item.keys as combo (combo)}<Kbd {combo} />{/each}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <p class="mt-4 text-caption text-fg-3">
    The timeline's keys work anywhere but in a text field; Delete and Enter in the media bin or the
    review act there, not on the timeline. Drag a file from the media bin onto a track to overwrite
    there; hold Ctrl or Cmd to insert. Hold Alt as you press a linked clip to select, move or trim
    that side alone; right-click a clip to link, unlink or detach its sound.
  </p>
</Modal>
