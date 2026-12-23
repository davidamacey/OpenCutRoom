// Which monitor has the keys when the source sits beside the programme: the one pressed or focused last.

/**
 * Calls `handler` for every press or focus inside the element, before the control pressed acts. An attachment, not
 * attributes: the element itself is no control. Outer elements hear it first, so an inner one has the last word.
 */
export function onPress(handler: () => void) {
  return (node: HTMLElement) => {
    node.addEventListener('pointerdown', handler, true);
    node.addEventListener('focusin', handler, true);
    return () => {
      node.removeEventListener('pointerdown', handler, true);
      node.removeEventListener('focusin', handler, true);
    };
  };
}
