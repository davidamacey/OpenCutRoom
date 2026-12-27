<!--
  The words as running text. Highlights are painted as attributes on the word spans, so playback, search and
  selection never re-render the thousands of words of a long transcript.
  Pointer: press to choose a word, drag or Shift+press to choose a passage. Keys: arrows move, Shift extends,
  Enter seeks, Delete cuts, Escape clears. Where the words can be put in another order (`onmove`): drag a paragraph by
  its handle, or a chosen passage by its words, or press Alt+Up or Alt+Down.
-->
<script lang="ts">
  import type { Paragraph } from '#lib/transcript/paragraphs.js';
  import { PassageDrag } from '#lib/transcript/passageDrag.svelte.js';
  import type { WordSpan } from '#lib/transcript/search.js';
  import { formatTime } from '#lib/format.js';
  import Icon from '#lib/components/ui/Icon.svelte';

  let {
    paragraphs,
    names,
    tracks,
    selection,
    current,
    follow,
    matches,
    hit,
    extending,
    onselect,
    onseek,
    oncut,
    onmove,
    onstep,
  }: {
    paragraphs: Paragraph[];
    /** Recording names, shown where the words come from more than one. */
    names: ReadonlyMap<string, string>;
    /** Track names, shown where voices overlap. */
    tracks: ReadonlyMap<string, string>;
    /** Word places chosen: `from` is where the choosing started. */
    selection: WordSpan | null;
    /** The word being heard, or -1. */
    current: number;
    /** Keep the heard word in view. */
    follow: boolean;
    matches: WordSpan[];
    hit: number;
    /** The next press extends the selection, for touch screens with no Shift key. */
    extending: boolean;
    onselect: (selection: WordSpan | null) => void;
    onseek: (index: number) => void;
    oncut: () => void;
    /** Put the words of `span` before the word at `before`. Left out where the words cannot be put in another order. */
    onmove?: (span: WordSpan, before: number) => void;
    /** Move the paragraphs of the chosen words up (-1) or down (1). */
    onstep?: (step: -1 | 1) => void;
  } = $props();

  /** Between words, as text: whitespace at the edge of a block is trimmed. */
  const SPACE = ' ';

  let root = $state<HTMLDivElement>();
  let dragging = false;
  const drag = new PassageDrag();

  const count = $derived(paragraphs.reduce((n, p) => n + p.words.length, 0));
  /** The word spans, in order. Reading `paragraphs` makes an effect repaint when the words change. */
  function nodes(): ArrayLike<HTMLElement> {
    void paragraphs;
    return root?.querySelectorAll<HTMLElement>('[data-w]') ?? [];
  }

  /** Put `attribute` on the words in `spans`; returns the undo. */
  function paint(spans: readonly WordSpan[], attribute: string) {
    const words = nodes();
    const painted: HTMLElement[] = [];
    for (const { from, to } of spans) {
      for (let i = Math.min(from, to); i <= Math.max(from, to); i++) {
        const node = words[i];
        if (!node) continue;
        node.setAttribute(attribute, '');
        painted.push(node);
      }
    }
    return () => painted.forEach((node) => node.removeAttribute(attribute));
  }

  $effect(() => paint(selection ? [selection] : [], 'data-selected'));
  $effect(() => paint(matches, 'data-match'));
  $effect(() => {
    const match = matches[hit];
    const undo = paint(match ? [match] : [], 'data-hit');
    if (match) nodes()[match.from]?.scrollIntoView?.({ block: 'nearest' });
    return undo;
  });
  $effect(() => {
    const undo = paint(current < 0 ? [] : [{ from: current, to: current }], 'data-current');
    if (follow && current >= 0) nodes()[current]?.scrollIntoView?.({ block: 'nearest' });
    return undo;
  });

  $effect(() => {
    const { drop, held } = drag;
    // A paragraph goes between two others, which the line above or below them shows.
    if (drop === null || held?.whole) return;
    const [at, attribute] = drop < count ? [drop, 'data-drop'] : [count - 1, 'data-drop-end'];
    return paint([{ from: at, to: at }], attribute);
  });

  function wordAt(target: EventTarget | null): number | undefined {
    const word = target instanceof Element ? target.closest<HTMLElement>('[data-w]') : null;
    return word ? Number(word.dataset.w) : undefined;
  }

  const spanOf = ({ words }: Paragraph): WordSpan => ({
    from: words[0].index,
    to: words.at(-1)!.index,
  });

  /** Which edge of `paragraph` marks the place a dragged paragraph would go to. */
  function lineAt(paragraph: Paragraph): 'above' | 'below' | undefined {
    const { from, to } = spanOf(paragraph);
    if (drag.drop === null || !drag.held?.whole) return undefined;
    if (drag.drop === from) return 'above';
    return drag.drop === count && to === count - 1 ? 'below' : undefined;
  }

  function choose(at: number) {
    onselect({ from: at, to: at });
    onseek(at);
  }

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    const handle =
      e.target instanceof Element ? e.target.closest<HTMLElement>('[data-handle]') : null;
    if (handle) {
      const span = spanOf(paragraphs[Number(handle.dataset.handle)]);
      onselect(span);
      drag.press(e, span, true);
      return;
    }
    const at = wordAt(e.target);
    if (at === undefined) return;
    if (selection && (e.shiftKey || extending)) {
      e.preventDefault();
      onselect({ from: selection.from, to: at });
      return;
    }
    // A finger drag scrolls; only a mouse or pen drags out a passage, or moves the one chosen.
    const mouse = e.pointerType !== 'touch';
    const chosen = selection && {
      from: Math.min(selection.from, selection.to),
      to: Math.max(selection.from, selection.to),
    };
    if (
      onmove &&
      mouse &&
      chosen &&
      chosen.from < chosen.to &&
      chosen.from <= at &&
      at <= chosen.to
    ) {
      drag.press(e, chosen, false, at);
      return;
    }
    dragging = mouse;
    choose(at);
  }

  function onpointermove(e: PointerEvent) {
    const over = drag.move(e, root);
    over?.scrollIntoView?.({ block: 'nearest' });
  }

  function onpointerup() {
    dragging = false;
    const { held, drop, moved, pressed } = drag.release();
    if (!held) return;
    if (drop !== null) onmove?.(held.span, drop);
    // Pressed and let go on the spot, a chosen word is a word pressed like any other.
    else if (!moved && pressed !== undefined) choose(pressed);
  }

  function onpointerover(e: PointerEvent) {
    const at = wordAt(e.target);
    if (dragging && selection && at !== undefined && e.buttons === 1) {
      onselect({ from: selection.from, to: at });
    }
  }

  function onkeydown(e: KeyboardEvent) {
    const paragraph = { ArrowUp: -1 as const, ArrowDown: 1 as const }[e.key];
    if (e.altKey && paragraph && onstep) {
      e.preventDefault();
      onstep(paragraph);
      return;
    }
    if (e.key === 'Escape' && drag.held) {
      e.preventDefault();
      e.stopPropagation();
      drag.release();
      return;
    }
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (step !== undefined) {
      e.preventDefault();
      const at = selection?.to ?? Math.max(current, 0);
      const to = Math.min(Math.max(at + (selection ? step : 0), 0), count - 1);
      onselect({ from: e.shiftKey && selection ? selection.from : to, to });
      nodes()[to]?.scrollIntoView?.({ block: 'nearest' });
    } else if (e.key === 'Enter' && selection) {
      e.preventDefault();
      onseek(Math.min(selection.from, selection.to));
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && selection) {
      e.preventDefault();
      oncut();
    } else if (e.key === 'Escape' && selection) {
      e.preventDefault();
      e.stopPropagation();
      onselect(null);
    }
  }
</script>

<svelte:window
  {onpointermove}
  {onpointerup}
  onpointercancel={() => {
    dragging = false;
    drag.release();
  }}
/>

<div
  bind:this={root}
  role="textbox"
  aria-readonly="true"
  aria-multiline="true"
  aria-label="Transcript words"
  tabindex="0"
  class="flex flex-col gap-3 select-none"
  {onpointerdown}
  {onpointerover}
  {onkeydown}
>
  {#each paragraphs as paragraph, i (paragraph.words[0].index)}
    <div
      data-from={paragraph.words[0].index}
      data-to={paragraph.words.at(-1)?.index}
      data-line={lineAt(paragraph)}
      class="border-y-2 border-transparent [contain-intrinsic-size:auto_4rem] [content-visibility:auto] data-[line=above]:border-t-accent data-[line=below]:border-b-accent"
    >
      {#if names.size > 1 && paragraph.mediaId !== paragraphs[i - 1]?.mediaId}
        <p class="truncate text-meta font-semibold text-fg-2">{names.get(paragraph.mediaId)}</p>
      {/if}
      <p class="text-caption text-fg-3 tabular-nums">
        {#if onmove}
          <span
            data-handle={i}
            title="Drag to move this paragraph (Alt+Up, Alt+Down)"
            class="inline-block cursor-grab touch-none align-middle hover:text-fg-1"
          >
            <Icon name="grip-vertical" size={14} />
          </span>
        {/if}
        {paragraph.start === undefined ? 'Not in the video' : formatTime(paragraph.start)}
        {#if paragraph.trackId}
          <span data-track class="ml-1 font-semibold text-fg-2">
            {tracks.get(paragraph.trackId)}
          </span>
        {/if}
        {#if paragraph.speaker}<span class="ml-1 text-fg-2">{paragraph.speaker}</span>{/if}
      </p>
      <p class="text-body break-words">
        {#each paragraph.words as word (word.index)}<span
            data-w={word.index}
            class="cursor-pointer rounded-chip hover:bg-surface-3 data-[current]:bg-accent-fill data-[drop-end]:border-r-2 data-[drop-end]:border-accent data-[drop]:border-l-2 data-[drop]:border-accent data-[hit]:outline-2 data-[hit]:outline-warn data-[match]:bg-warn-soft data-[selected]:bg-accent-soft data-[selected]:text-accent-text {word.cut
              ? 'text-fg-3 line-through'
              : ''}"
          >
            {word.word.text}
          </span>{SPACE}{/each}
      </p>
    </div>
  {/each}
</div>
