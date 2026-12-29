// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import Composer from './Composer.svelte';

function open() {
  let taken = () => {};
  const onsend = vi.fn(() => new Promise<void>((resolve) => (taken = resolve)));
  const target = mountUi(Composer as never, {
    skills: [],
    placeholder: 'Ask',
    sendLabel: 'Send',
    disabled: false,
    onsend,
  });
  const box = target.querySelector('textarea')!;
  const type = (value: string) => {
    box.value = value;
    box.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
  };
  const send = () => {
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    flushSync();
  };
  return { box, type, send, onsend, take: () => taken() };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('Composer', () => {
  it('clears the message once it is taken', async () => {
    const { box, type, send, onsend, take } = open();
    type('cut the ums');
    send();
    expect(onsend).toHaveBeenCalledWith('cut the ums');
    take();
    await settled();
    flushSync();
    expect(box.value).toBe('');
  });

  it('keeps what was typed while the message was on its way', async () => {
    const { box, type, send, take } = open();
    type('cut the ums');
    send();
    type('cut the ums and add captions');
    take();
    await settled();
    flushSync();
    expect(box.value).toBe('cut the ums and add captions');
  });

  it('does not send on the Enter that ends a composition, as in Safari', () => {
    const { box, type, onsend } = open();
    type('字幕');
    const enter = new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true });
    box.dispatchEvent(enter);
    box.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true })
    );
    expect(onsend).not.toHaveBeenCalled();
  });
});
