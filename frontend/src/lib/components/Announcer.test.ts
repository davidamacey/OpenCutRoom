// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { announce } from '#lib/announce.svelte.js';
import { mountUi } from '#lib/test/mountUi.js';
import Announcer from './Announcer.svelte';

describe('Announcer', () => {
  it('says what is announced while it is on the page, not what was said before it opened', () => {
    announce('V1 is locked: unlock it to edit its clips.');
    const el = mountUi(Announcer as never);
    const status = el.querySelector('[role="status"]')!;
    expect(status.textContent).toBe('');

    announce('Saved.');
    flushSync();
    expect(status.textContent).toBe('Saved.');
  });
});
