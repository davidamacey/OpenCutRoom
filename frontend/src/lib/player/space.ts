/**
 * Whether the focused element uses Space itself. A timeline clip is a button only so it can be focused and selected:
 * after clicking one, Space must still play.
 */
export function spaceIsTaken(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  const control = target.closest('button, a, summary');
  return control !== null && !control.hasAttribute('data-clip');
}
