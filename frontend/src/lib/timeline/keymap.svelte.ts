// The keys the editor has changed, kept in this browser. A command not listed keeps the keys its table gives it.
export type Keymap = Record<string, readonly string[]>;

const SAVED = 'cutroom.keys';

function load(): Keymap {
  try {
    const stored: unknown = JSON.parse(globalThis.window?.localStorage.getItem(SAVED) ?? '{}');
    return Object.fromEntries(
      Object.entries(stored ?? {}).filter(
        ([, keys]) => Array.isArray(keys) && keys.every((k) => typeof k === 'string')
      )
    ) as Keymap;
  } catch {
    // No storage, or something else's text in it: the tables' keys.
    return {};
  }
}

let changed = $state.raw<Keymap>(load());

export const keymap = (): Keymap => changed;

export const keysOf = (id: string, defaults: readonly string[]): readonly string[] =>
  changed[id] ?? defaults;

export function saveKeymap(next: Keymap) {
  changed = next;
  try {
    const storage = globalThis.window?.localStorage;
    if (Object.keys(next).length) storage?.setItem(SAVED, JSON.stringify(next));
    else storage?.removeItem(SAVED);
  } catch {
    // Storage full or blocked: the keys hold until the page is reloaded.
  }
}
