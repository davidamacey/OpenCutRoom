// The timeline's keys. Play, shuttle and frame steps belong to the player.

export type Command =
  | 'blade'
  | 'lift'
  | 'rippleDelete'
  | 'markIn'
  | 'markOut'
  | 'clearRange'
  | 'toggleSnap'
  | 'zoomIn'
  | 'zoomOut'
  | 'cancel'
  | 'undo'
  | 'redo';

export type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

const PLAIN: Record<string, Command> = {
  b: 'blade',
  i: 'markIn',
  o: 'markOut',
  x: 'clearRange',
  n: 'toggleSnap',
  '=': 'zoomIn',
  '+': 'zoomIn',
  '-': 'zoomOut',
  escape: 'cancel',
};

export function commandFor(press: KeyPress): Command | null {
  if (press.altKey) return null;
  const key = press.key.toLowerCase();
  if (press.ctrlKey || press.metaKey) {
    if (key === 'z') return press.shiftKey ? 'redo' : 'undo';
    return key === 'y' ? 'redo' : null;
  }
  if (key === 'delete' || key === 'backspace') return press.shiftKey ? 'rippleDelete' : 'lift';
  return Object.hasOwn(PLAIN, key) ? PLAIN[key] : null;
}
