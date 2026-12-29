<!--
  The clip menu, opened by a right click or the menu key on a clip: link and unlink, detach sound,
  make, open and take apart a compound clip, split and delete.
  The ARIA menu pattern, as ui/Menu.svelte has it, opened at a point instead of under a button.
  https://www.w3.org/WAI/ARIA/apg/patterns/menu/
-->
<script lang="ts">
  import { findClipLocation, isCompoundClip, isCompoundId } from '@scarlet/timeline';
  import Kbd from '#lib/components/ui/Kbd.svelte';
  import { engine } from '#lib/engine/client.js';
  import { toggleBeats } from '#lib/timeline/beats.js';
  import { compoundOn } from '#lib/timeline/compound.js';
  import { replaceWithSource } from '#lib/timeline/fit.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { keyFor } from '#lib/timeline/keyboard.js';
  import { detachSoundOps } from '#lib/timeline/linked.js';
  import { splitAtShotChanges } from '#lib/timeline/shotCuts.js';

  let { controller }: { controller: TimelineController } = $props();

  interface Item {
    id: string;
    label: string;
    combo?: string;
    disabled?: boolean;
    run: () => void;
  }

  const MARGIN = 8;
  let root = $state<HTMLDivElement>();
  let width = $state(0);
  let height = $state(0);
  /** As near the pointer as leaves the whole menu in the window. */
  const within = (at: number, size: number, room: number) =>
    Math.max(MARGIN, Math.min(at, room - size - MARGIN));
  const menu = $derived(controller.menu);
  const selected = $derived(controller.session.selectedClipIds);
  const base = $derived(controller.base);
  const linked = $derived(
    !!base && selected.some((id) => findClipLocation(base, id)?.clip.link !== undefined)
  );
  const tracks = $derived(
    new Set(base ? selected.map((id) => findClipLocation(base, id)?.track.id) : []).size
  );
  const items: Item[] = $derived(build(menu?.clipId));

  /** The clip's id is taken here: a command runs after the menu has closed, and `menu` is null by then. */
  function build(clipId: string | undefined): Item[] {
    if (!clipId || !base) return [];
    return [
      {
        id: 'link',
        label: linked ? 'Unlink' : 'Link',
        combo: keyFor('toggleLink'),
        disabled: !linked && tracks < 2,
        run: () => void controller.toggleLink(),
      },
      ...(detachSoundOps(base, clipId, controller.media).length
        ? [
            {
              id: 'detach',
              label: 'Detach sound to its own track',
              run: () => void controller.detachSound(clipId),
            },
          ]
        : []),
      ...compoundItems(clipId),
      ...replaceItems(clipId),
      ...beatItem(clipId),
      ...shotItem(clipId),
      {
        id: 'split',
        label: 'Split at the playhead',
        combo: keyFor('blade'),
        run: () => void controller.run('blade'),
      },
      {
        id: 'delete',
        label: 'Delete, leaving the gap',
        combo: keyFor('lift'),
        run: () => void controller.run('lift'),
      },
      {
        id: 'ripple',
        label: 'Delete and close up',
        combo: keyFor('rippleDelete'),
        run: () => void controller.run('rippleDelete'),
      },
    ];
  }

  function compoundItems(clipId: string): Item[] {
    const make: Item = {
      id: 'compound',
      label: 'Make a compound clip',
      combo: keyFor('makeCompound'),
      run: () => void controller.run('makeCompound'),
    };
    if (!base || !compoundOn(base, clipId)) return [make];
    return [
      {
        id: 'open-compound',
        label: 'Open the compound clip',
        combo: keyFor('openCompound'),
        run: () => void controller.openCompound([clipId]),
      },
      {
        id: 'break-compound',
        label: 'Take the compound clip apart',
        combo: keyFor('breakCompound'),
        run: () => void controller.run('breakCompound'),
      },
      ...(selected.length > 1 ? [make] : []),
    ];
  }

  /** The file open in the source monitor takes the clip's place. */
  function replaceItems(clipId: string): Item[] {
    const clip = base && findClipLocation(base, clipId)?.clip;
    if (clip?.kind !== 'media' || isCompoundClip(clip) || !controller.session.sourceMediaId)
      return [];
    return [
      {
        id: 'replace',
        label: 'Replace with the source',
        run: () => void replaceWithSource(controller, 'replace', clipId),
      },
      {
        id: 'fit-fill',
        label: 'Fit to fill with the source',
        run: () => void replaceWithSource(controller, 'fit', clipId),
      },
    ];
  }

  /** Beats are read from a sound file playing on a sound track. */
  function beatItem(clipId: string): Item[] {
    const at = base && findClipLocation(base, clipId);
    if (at?.track.kind !== 'audio' || at.clip.kind !== 'media' || isCompoundClip(at.clip))
      return [];
    const { mediaId, sourceIn: from, sourceOut: to } = at.clip;
    if (controller.media.get(mediaId)?.kind !== 'audio') return [];
    const shown = controller.beatReading?.mediaId === mediaId;
    return [
      {
        id: 'beats',
        label: shown ? 'Hide beats' : 'Show beats',
        disabled: controller.beatsLoading,
        run: () => void toggleBeats(controller, engine, mediaId, { from, to }),
      },
    ];
  }

  /** Shot changes are found in a video's picture. */
  function shotItem(clipId: string): Item[] {
    const at = base && findClipLocation(base, clipId);
    if (at?.track.kind !== 'video' || at.clip.kind !== 'media' || at.clip.freezeFrame) return [];
    if (isCompoundId(at.clip.mediaId)) return [];
    if (controller.media.get(at.clip.mediaId)?.kind !== 'video') return [];
    return [
      {
        id: 'shots',
        label: 'Split at shot changes',
        run: () => void splitAtShotChanges(controller, clipId),
      },
    ];
  }

  function close() {
    controller.menu = null;
  }

  function focusFirst(node: HTMLElement) {
    queueMicrotask(() =>
      node.querySelector<HTMLElement>('[role="menuitem"]:not([disabled])')?.focus()
    );
  }

  function onkeydown(e: KeyboardEvent) {
    // The menu's keys are its own, not the timeline's.
    e.stopPropagation();
    if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault();
      close();
      return;
    }
    const els = Array.from(
      root?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([disabled])') ?? []
    );
    const at = els.indexOf(document.activeElement as HTMLElement);
    const next = {
      ArrowDown: (at + 1) % els.length,
      ArrowUp: (at - 1 + els.length) % els.length,
      Home: 0,
      End: els.length - 1,
    }[e.key];
    if (next === undefined || !els.length) return;
    e.preventDefault();
    els[next].focus();
  }

  function outside(e: Event) {
    if (menu && root && !root.contains(e.target as Node)) close();
  }
</script>

<svelte:window onpointerdown={outside} onblur={close} />

{#if menu && items.length}
  <div
    bind:this={root}
    bind:offsetWidth={width}
    bind:offsetHeight={height}
    role="menu"
    tabindex="-1"
    aria-label="Clip"
    class="fixed z-40 max-h-[calc(100dvh-1rem)] w-80 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-card border border-line bg-surface-3 py-1 shadow-e3"
    style:left="{within(menu.x, width, window.innerWidth)}px"
    style:top="{within(menu.y, height, window.innerHeight)}px"
    {onkeydown}
    {@attach focusFirst}
  >
    {#each items as item (item.id)}
      <button
        type="button"
        role="menuitem"
        class="flex min-h-9 w-full items-center justify-between gap-2 px-3 py-1.5 text-left text-body hover:bg-surface-2 focus-visible:bg-surface-2 disabled:opacity-50"
        disabled={item.disabled}
        onclick={() => {
          close();
          item.run();
        }}
      >
        <span>{item.label}</span>
        {#if item.combo}<Kbd combo={item.combo} />{/if}
      </button>
    {/each}
  </div>
{/if}
