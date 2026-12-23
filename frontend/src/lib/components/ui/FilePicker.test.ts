// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import FilePicker from './FilePicker.svelte';

describe('FilePicker', () => {
  it('keeps the native input, labels it with a button and reports the chosen files', () => {
    const onchange = vi.fn();
    const el = mountUi(FilePicker, { label: 'Audio or video', multiple: true, onchange });
    const input = el.querySelector<HTMLInputElement>('input[type="file"]')!;
    expect(input.classList).toContain('sr-only');
    expect(el.querySelector(`label[for="${input.id}"]`)!.textContent).toContain('Choose file');

    const files = [new File(['x'], 'a.wav'), new File(['x'], 'b.wav')];
    Object.defineProperty(input, 'files', { value: files, configurable: true });
    input.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(el.textContent).toContain('2 files');
    expect(onchange).toHaveBeenCalledWith(files);
  });
});
