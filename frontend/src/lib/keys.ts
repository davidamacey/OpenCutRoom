/** Keyboard helpers: how a key combo is spelled, matched and shown. */

const NAMES: Record<string, string> = {
  ' ': 'Space',
  space: 'Space',
  escape: 'Esc',
  delete: 'Delete',
  backspace: 'Backspace',
  home: 'Home',
  end: 'End',
  enter: 'Enter',
  arrowleft: 'Left',
  arrowright: 'Right',
  arrowup: 'Up',
  arrowdown: 'Down',
  ctrl: 'Ctrl',
  shift: 'Shift',
  alt: 'Alt',
};

export function formatKey(combo: string): string {
  return combo
    .split('+')
    .map((part) => NAMES[part.toLowerCase()] ?? part.toUpperCase())
    .join('+');
}

/** True while the key press belongs to a form field or an open dialog, not to the page. */
export function typingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  return !!target.closest(
    'input, textarea, select, [contenteditable]:not([contenteditable="false"]), dialog, [role="menu"]'
  );
}

/**
 * Keys a focused control outside the timeline and player uses itself: Delete on a file must never delete clips, and Up
 * and Down scroll the list that has focus.
 */
const CONTROL_KEYS = new Set(['Delete', 'Backspace', 'Enter', 'ArrowUp', 'ArrowDown']);

/**
 * True when a key press may drive the timeline: anywhere but a field, a dialog or a menu, so a click in the media bin
 * or the review does not silence the timeline's keys. Outside the areas marked `data-timeline-keys` (the timeline and
 * the player), Delete, Backspace, Enter, Up and Down stay with the control that has focus.
 */
export function timelineKeyTarget(target: EventTarget | null, key: string): boolean {
  if (!(target instanceof Element)) return true;
  if (typingTarget(target)) return false;
  if (target === target.ownerDocument.body || target === target.ownerDocument.documentElement) {
    return true;
  }
  return !CONTROL_KEYS.has(key) || !!target.closest('[data-timeline-keys]');
}

export type KeyPress = Pick<
  KeyboardEvent,
  'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'
> & {
  /** The physical key, which decides an Alt combo: Option changes the character macOS types. */
  code?: string;
};

export interface Combo {
  key: string;
  /** Ctrl or Cmd. */
  mod: boolean;
  shift: boolean;
  alt: boolean;
}

/** A combo as the tables spell it: the key last, so `+` alone and `ctrl++` both name the plus key. */
export function parseCombo(combo: string): Combo {
  const parts = combo.split('+');
  const key = parts.at(-1) || '+';
  const held = parts.slice(0, -1);
  return {
    key,
    mod: held.includes('ctrl'),
    shift: held.includes('shift'),
    alt: held.includes('alt'),
  };
}

const PHYSICAL: Record<string, string> = { BracketLeft: '[', BracketRight: ']' };

/**
 * The key pressed, as a combo names it. Alt takes the physical letter, and the brackets take theirs with Shift too, so
 * a combo reads `shift+[` and not `{`.
 */
function pressedKey(press: KeyPress): string {
  const bracket = press.shiftKey || press.altKey ? PHYSICAL[press.code ?? ''] : undefined;
  const letter = press.altKey ? /^Key([A-Z])$/.exec(press.code ?? '')?.[1] : undefined;
  const key = (bracket ?? letter ?? press.key).toLowerCase();
  return key === ' ' ? 'space' : key;
}

/**
 * The binding a press means. A combo that matches exactly wins; else a combo without Shift takes the press with Shift
 * held, unless its binding says `shift: false`.
 */
export function matchKeys<T extends { keys: readonly string[]; shift?: false }>(
  press: KeyPress,
  bindings: readonly T[]
): T | null {
  const key = pressedKey(press);
  const mod = press.ctrlKey || press.metaKey;
  const find = (exact: boolean) =>
    bindings.find((b) =>
      b.keys.map(parseCombo).some((c) => {
        if (c.key !== key || c.mod !== mod || c.alt !== press.altKey) return false;
        if (c.shift === press.shiftKey) return true;
        return !exact && !c.shift && b.shift !== false;
      })
    );
  return find(true) ?? find(false) ?? null;
}

/** A press as a combo to keep; null for a modifier alone. Shift is part of a symbol such as `?`, so it is left out. */
export function comboOf(press: KeyPress): string | null {
  const key = pressedKey(press);
  if (['shift', 'control', 'alt', 'meta', 'dead', 'altgraph'].includes(key)) return null;
  const shift = press.shiftKey && (key.length > 1 || /[a-z[\]]/.test(key));
  return [
    ...(press.ctrlKey || press.metaKey ? ['ctrl'] : []),
    ...(press.altKey ? ['alt'] : []),
    ...(shift ? ['shift'] : []),
    key,
  ].join('+');
}
