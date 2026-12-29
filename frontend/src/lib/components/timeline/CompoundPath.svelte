<!-- While a compound clip is open: the way back out, one step for each it lies in, and its name. -->
<script lang="ts">
  import Icon from '#lib/components/ui/Icon.svelte';
  import { compoundUses } from '#lib/timeline/compound.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { keyHint } from '#lib/timeline/keyboard.js';

  let { controller }: { controller: TimelineController } = $props();

  const session = $derived(controller.session);
  const opened = $derived(session.opened);
  const names = $derived(session.openedNames);
  const name = $derived(controller.base?.name ?? '');
  const uses = $derived(
    opened.length && session.timeline ? compoundUses(session.timeline, opened.at(-1)!.id) : 0
  );

  function rename(input: HTMLInputElement) {
    const next = input.value.trim();
    if (!next || next === name) input.value = name;
    else
      void controller.commit(
        [{ op: 'setTimeline', patch: { name: next } }],
        'Rename a compound clip'
      );
  }
</script>

{#if opened.length}
  <nav
    aria-label="Open compound clip"
    class="flex flex-wrap items-center gap-1 border-b border-line bg-accent-soft p-1 text-control"
  >
    <button
      type="button"
      class="btn-sm"
      title="Go back ({keyHint('closeCompound')})"
      onclick={() => void controller.run('closeCompound')}
    >
      <Icon name="arrow-left" /> Back
    </button>
    <button type="button" class="btn-sm btn-ghost" onclick={() => session.closeCompound(0)}>
      Whole video
    </button>
    {#each names.slice(0, -1) as step, i (opened[i].id)}
      <Icon name="chevron-right" size={12} />
      <button type="button" class="btn-sm btn-ghost" onclick={() => session.closeCompound(i + 1)}>
        {step}
      </button>
    {/each}
    <Icon name="chevron-right" size={12} />
    <input
      class="input h-7 w-48 py-0"
      aria-label="Name of the compound clip"
      aria-current="page"
      value={name}
      onchange={(e) => rename(e.currentTarget)}
      onkeydown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
    />
    <span class="text-meta text-fg-2">
      {uses > 1
        ? `Edits here change all ${uses} clips that play it.`
        : 'Edits here change the clip that plays it.'}
    </span>
  </nav>
{/if}
