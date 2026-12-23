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
 * True when a key press may drive the timeline: focus is on the page itself, or inside an area marked
 * `data-timeline-keys` (the timeline and the player), and not in a field there. Focus in the media bin, the review or a
 * side panel keeps its own keys, so Delete on a file never deletes timeline clips.
 */
export function timelineKeyTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return true;
  if (typingTarget(target)) return false;
  if (target === target.ownerDocument.body || target === target.ownerDocument.documentElement) {
    return true;
  }
  return !!target.closest('[data-timeline-keys]');
}
