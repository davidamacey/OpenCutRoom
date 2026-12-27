// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { commandFor } from '#lib/timeline/keyboard.js';
import { resetAll } from '#lib/timeline/shortcutGroups.js';
import ShortcutsSheet from './ShortcutsSheet.svelte';

beforeAll(() => {
  // jsdom has no showModal.
  HTMLDialogElement.prototype.showModal ??= function () {};
  HTMLDialogElement.prototype.close ??= function () {};
});
afterEach(resetAll);

const press = (key: string) => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
});

function type(key: string) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  document.body.dispatchEvent(event);
  flushSync();
  return event;
}

function click(el: Element, name: string) {
  el.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!.click();
  flushSync();
}

describe('ShortcutsSheet', () => {
  it('takes the next key pressed, shows a conflict, and resets', () => {
    const onclose = vi.fn();
    const el = mountUi(ShortcutsSheet as never, { onclose });
    click(el, 'Change the key for Split at the playhead');
    expect(type('v').defaultPrevented).toBe(true);
    expect(el.querySelector('[role="alert"]')!.textContent).toContain('already');
    click(el, 'Change the key for Split at the playhead');
    type('h');
    expect(commandFor(press('h'))).toBe('blade');
    expect(el.querySelector('[role="alert"]')).toBeNull();
    click(el, 'Reset the key for Split at the playhead');
    expect(commandFor(press('c'))).toBe('blade');
  });

  it('stops waiting for a key on Escape, without closing', () => {
    const onclose = vi.fn();
    const el = mountUi(ShortcutsSheet as never, { onclose });
    click(el, 'Change the key for Split at the playhead');
    expect(type('Escape').defaultPrevented).toBe(true);
    type('h');
    expect(commandFor(press('h'))).toBeNull();
    expect(onclose).not.toHaveBeenCalled();
  });

  it('takes a preset', () => {
    const el = mountUi(ShortcutsSheet as never, { onclose: vi.fn() });
    const select = el.querySelector('select')!;
    select.value = 'finalCut';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(commandFor(press('d'))).toBe('overwrite');
  });
});
