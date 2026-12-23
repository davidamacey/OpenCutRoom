/** Keyboard helpers for the labelling shortcuts. */

const NAMES: Record<string, string> = {
  ' ': 'Space',
  space: 'Space',
  escape: 'Esc',
  delete: 'Delete',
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
