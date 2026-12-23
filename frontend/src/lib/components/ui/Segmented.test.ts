// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import Segmented from './Segmented.svelte';

const options = [
  { value: 'small', label: 'Small' },
  { value: 'base', label: 'Base' },
  { value: 'large', label: 'Large', disabled: true },
];

describe('Segmented', () => {
  it('is a radiogroup with one checked radio, the only tab stop', () => {
    const el = mountUi(Segmented, { options, value: 'base', label: 'Model', onchange: vi.fn() });
    const radios = [...el.querySelectorAll<HTMLButtonElement>('[role="radio"]')];
    expect(radios.map((r) => r.getAttribute('aria-checked'))).toEqual(['false', 'true', 'false']);
    expect(radios.map((r) => r.tabIndex)).toEqual([-1, 0, -1]);
  });

  it('arrow keys move over the enabled options only', () => {
    const onchange = vi.fn();
    const el = mountUi(Segmented, { options, value: 'base', label: 'Model', onchange });
    const group = el.querySelector('[role="radiogroup"]')!;
    group.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    expect(onchange).toHaveBeenLastCalledWith('small');
  });
});
