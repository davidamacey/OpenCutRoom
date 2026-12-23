// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import PanelSplit from './PanelSplit.svelte';

function split(value: number, area?: HTMLElement) {
  const root = mountUi(PanelSplit as never, {
    value,
    min: 20,
    max: 75,
    area,
    label: 'Resize the timeline',
    controls: 'timeline',
  });
  return root.querySelector<HTMLElement>('[role="separator"]')!;
}

const press = (el: HTMLElement, key: string) => {
  el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  flushSync();
  return Number(el.getAttribute('aria-valuenow'));
};

describe('PanelSplit', () => {
  it('is a focusable separator that the arrow keys, Home and End move within its bounds', () => {
    const bar = split(45);
    expect(bar.tabIndex).toBe(0);
    expect(press(bar, 'ArrowUp')).toBe(50);
    expect(press(bar, 'ArrowDown')).toBe(45);
    expect(press(bar, 'Home')).toBe(75);
    expect(press(bar, 'ArrowUp')).toBe(75);
    expect(press(bar, 'End')).toBe(20);
  });

  it('follows the pointer while dragged, as a share of the area below it', () => {
    const area = document.createElement('div');
    area.getBoundingClientRect = () => ({ top: 0, bottom: 1000, height: 1000 }) as DOMRect;
    const bar = split(45, area);
    bar.setPointerCapture = () => {};
    bar.dispatchEvent(new MouseEvent('pointerdown', { button: 0, bubbles: true }));
    bar.dispatchEvent(new MouseEvent('pointermove', { clientY: 400, bubbles: true }));
    bar.dispatchEvent(new MouseEvent('pointerup', { bubbles: true }));
    flushSync();
    expect(Number(bar.getAttribute('aria-valuenow'))).toBe(60);
    bar.dispatchEvent(new MouseEvent('pointermove', { clientY: 100, bubbles: true }));
    flushSync();
    expect(Number(bar.getAttribute('aria-valuenow'))).toBe(60);
  });
});
