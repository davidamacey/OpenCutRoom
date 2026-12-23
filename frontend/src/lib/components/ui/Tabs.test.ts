// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import Tabs from './Tabs.svelte';

const items = [
  { id: 'a', label: 'One' },
  { id: 'b', label: 'Two', count: 4 },
  { id: 'c', label: 'Three' },
];
const mount = (value: string, onselect = vi.fn()) =>
  mountUi(Tabs, { items, value, label: 'Sections', idPrefix: 'x', onselect });

describe('Tabs', () => {
  it('only the selected tab is a tab stop, and a click selects', () => {
    const onselect = vi.fn();
    const tabs = mount('a', onselect).querySelectorAll<HTMLButtonElement>('[role="tab"]');
    expect(tabs[0].getAttribute('aria-selected')).toBe('true');
    expect(tabs[0].tabIndex).toBe(0);
    expect(tabs[1].tabIndex).toBe(-1);
    expect(tabs[1].textContent).toContain('4');
    tabs[1].click();
    expect(onselect).toHaveBeenCalledWith('b');
  });

  it('arrow keys move and wrap', () => {
    const onselect = vi.fn();
    const list = mount('c', onselect).querySelector('[role="tablist"]')!;
    list.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    flushSync();
    expect(onselect).toHaveBeenLastCalledWith('a');
    list.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }));
    expect(onselect).toHaveBeenLastCalledWith('a');
  });
});
