// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import ToolKeysCard from './ToolKeysCard.svelte';

const fake = vi.hoisted(() => {
  const made = { id: 'key_1', name: 'Open WebUI', scope: 'read', hint: 'ocr_...ab' };
  const keys: (typeof made)[] = [];
  return {
    SCOPES: [{ value: 'read', label: 'Look', hint: 'Looks only.' }],
    toolServerUrl: (origin: string) => `${origin}/tools`,
    listToolKeys: vi.fn(async () => [...keys]),
    createToolKey: vi.fn(async () => {
      keys.push(made);
      return { item: made, key: 'the-new-key' };
    }),
    revokeToolKey: vi.fn(async () => {
      keys.length = 0;
    }),
  };
});
vi.mock('#lib/tools/keys.js', () => fake);

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false;
  };
});

const button = (el: Element, label: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!;

describe('tool keys', () => {
  it('confirms with "Revoke", and takes the new key off the screen once it is revoked', async () => {
    const el = mountUi(ToolKeysCard as never);
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    const shown = () => el.querySelector<HTMLInputElement>('input[readonly]');
    await vi.waitFor(() => expect(shown()?.value).toBe('the-new-key'));
    await vi.waitFor(() => expect(button(el, 'Revoke')).toBeDefined());
    button(el, 'Revoke').click();
    flushSync();
    const confirm = el.querySelector<HTMLButtonElement>('dialog .btn-danger')!;
    expect(confirm.textContent).toBe('Revoke');
    confirm.click();
    await vi.waitFor(() => expect(fake.revokeToolKey).toHaveBeenCalledWith('key_1'));
    await vi.waitFor(() => expect(shown()).toBeNull());
  });
});
