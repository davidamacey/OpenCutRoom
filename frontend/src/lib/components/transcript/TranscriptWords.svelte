<!--
  The words as running text. Highlights are painted as attributes on the word spans, so playback, search and
  selection never re-render the thousands of words of a long transcript.
  Pointer: press to choose a word, drag or Shift+press to choose a passage. Keys: arrows move, Shift extends,
  Enter seeks, Delete cuts, Escape clears.
-->
<script lang="ts">
  import type { Paragraph } from '#lib/transcript/paragraphs.js';
  import type { WordSpan } from '#lib/transcript/search.js';
  import { formatTime } from '#lib/format.js';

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
  } = $props();

  /** Between words, as text: whitespace at the edge of a block is trimmed. */
  const SPACE = ' ';

  let root = $state<HTMLDivElement>();
  let dragging = false;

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

  function wordAt(target: EventTarget | null): number | undefined {
    const word = target instanceof Element ? target.closest<HTMLElement>('[data-w]') : null;
    return word ? Number(word.dataset.w) : undefined;
  }

  function onpointerdown(e: PointerEvent) {
    const at = wordAt(e.target);
    if (at === undefined || e.button !== 0) return;
    if (selection && (e.shiftKey || extending)) {
      e.preventDefault();
      onselect({ from: selection.from, to: at });
      return;
    }
    // A finger drag scrolls; only a mouse or pen drags out a passage.
    dragging = e.pointerType !== 'touch';
    onselect({ from: at, to: at });
    onseek(at);
  }

  function onpointerover(e: PointerEvent) {
    const at = wordAt(e.target);
    if (dragging && selection && at !== undefined && e.buttons === 1) {
      onselect({ from: selection.from, to: at });
    }
  }

  function onkeydown(e: KeyboardEvent) {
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

<svelte:window onpointerup={() => (dragging = false)} />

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
    <div class="[contain-intrinsic-size:auto_4rem] [content-visibility:auto]">
      {#if names.size > 1 && paragraph.mediaId !== paragraphs[i - 1]?.mediaId}
        <p class="truncate text-meta font-semibold text-fg-2">{names.get(paragraph.mediaId)}</p>
      {/if}
      <p class="text-caption text-fg-3 tabular-nums">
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
            class="cursor-pointer rounded-chip hover:bg-surface-3 data-[current]:bg-accent-fill data-[hit]:outline-2 data-[hit]:outline-warn data-[match]:bg-warn-soft data-[selected]:bg-accent-soft data-[selected]:text-accent-text {word.cut
              ? 'text-fg-3 line-through'
              : ''}"
          >
            {word.word.text}
          </span>{SPACE}{/each}
      </p>
    </div>
  {/each}
</div>
