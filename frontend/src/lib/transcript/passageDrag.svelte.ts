// A passage of the transcript held by the pointer, and the place among the words it would be put. The page's marks tell
// where words are: `data-w` on a word, `data-from` and `data-to` on a paragraph.
import type { WordSpan } from './search.js';

/** Pointer travel under which a press is a click, not a drag. */
const SLOP_PX = 3;

interface Held {
  span: WordSpan;
  /** Whole paragraphs, which go between paragraphs and not inside one. */
  whole: boolean;
}

export class PassageDrag {
  held = $state.raw<Held | null>(null);
  /** The passage goes before the word at this place; null where it would stay as it is. */
  drop = $state<number | null>(null);
  #from = { x: 0, y: 0 };
  #moved = false;
  #pressed: number | undefined;

  /** `word` is the one pressed, when the passage is held by its words. */
  press(e: PointerEvent, span: WordSpan, whole: boolean, word?: number): void {
    this.held = { span, whole };
    this.drop = null;
    this.#from = { x: e.clientX, y: e.clientY };
    this.#moved = false;
    this.#pressed = word;
  }

  /** Follow the pointer; returns what it is over inside `root`, to keep in view. */
  move(e: PointerEvent, root: HTMLElement | undefined): Element | null {
    const { held } = this;
    if (!held) return null;
    this.#moved ||= Math.hypot(e.clientX - this.#from.x, e.clientY - this.#from.y) >= SLOP_PX;
    if (!this.#moved) return null;
    // A finger's events go to where it was put down, so what lies under it is looked up.
    const under = document.elementFromPoint?.(e.clientX, e.clientY) ?? e.target;
    const found = under instanceof Element && root?.contains(under) ? under : null;
    const word = held.whole ? null : (found?.closest<HTMLElement>('[data-w]') ?? null);
    const paragraph = found?.closest<HTMLElement>('[data-from]') ?? null;
    let before: number | null = null;
    if (word) {
      const { left, width } = word.getBoundingClientRect();
      before = Number(word.dataset.w) + (e.clientX > left + width / 2 ? 1 : 0);
    } else if (paragraph) {
      const { top, height } = paragraph.getBoundingClientRect();
      const { from, to } = paragraph.dataset;
      before = e.clientY > top + height / 2 ? Number(to) + 1 : Number(from);
    }
    const { from, to } = held.span;
    this.drop = before === null || (before >= from && before <= to + 1) ? null : before;
    return word ?? paragraph;
  }

  /** Let go, or give up: what was held, where it goes and whether the pointer went anywhere. */
  release() {
    const { held, drop } = this;
    this.held = null;
    this.drop = null;
    return { held, drop, moved: this.#moved, pressed: this.#pressed };
  }
}
