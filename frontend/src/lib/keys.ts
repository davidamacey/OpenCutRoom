/** Keyboard helpers for the labelling shortcuts. */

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
