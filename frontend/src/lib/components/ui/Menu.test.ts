// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import Menu from './Menu.svelte';

const tick = () => new Promise((r) => setTimeout(r));

function open() {
  const first = vi.fn();
  const second = vi.fn();
  const el = mountUi(Menu, {
    label: 'Analyze',
    items: [
      { id: 'a', label: 'Full analysis', hint: 'Every step', onselect: first },
      { id: 'b', label: 'Transcribe', onselect: second },
    ],
  });
  const trigger = el.querySelector<HTMLButtonElement>('[aria-haspopup]')!;
  trigger.click();
  flushSync();
  return { el, trigger, first, second };
}

describe('Menu', () => {
  it('opens with focus on the first item and moves with the arrows', async () => {
    const { el } = open();
    await tick();
    const items = el.querySelectorAll<HTMLElement>('[role="menuitem"]');
    expect(document.activeElement).toBe(items[0]);
    items[0].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    expect(document.activeElement).toBe(items[1]);
  });

  it('runs the chosen action and closes', () => {
    const { el, second, trigger } = open();
    el.querySelectorAll<HTMLElement>('[role="menuitem"]')[1].click();
    flushSync();
    expect(second).toHaveBeenCalledOnce();
    expect(el.querySelector('[role="menu"]')).toBeNull();
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
  });

  it('closes on Escape and returns focus to the button', () => {
    const { el, trigger, first } = open();
    el.querySelector('[role="menu"]')!.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
    );
    flushSync();
    expect(el.querySelector('[role="menu"]')).toBeNull();
    expect(document.activeElement).toBe(trigger);
    expect(first).not.toHaveBeenCalled();
  });
});
