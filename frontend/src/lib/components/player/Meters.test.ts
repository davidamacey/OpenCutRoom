// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import Meters from './Meters.svelte';

const meter = vi.hoisted(() => ({
  listen: vi.fn(),
  stop: vi.fn(),
  wake: vi.fn(),
  read: vi.fn(() => []),
}));
const ask = vi.hoisted(() => vi.fn(async () => meter));
vi.mock('#lib/player/meters.js', async (original) => ({
  ...(await original()),
  Meter: { for: ask },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({
  editorSession: () => ({ projectId: 'p1', timeline: { version: 'v1' } }),
}));
vi.stubGlobal('AudioContext', class {});

afterEach(() => {
  localStorage.clear();
  vi.clearAllMocks();
});

const toggle = (root: HTMLElement) =>
  [...root.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Meters')!;

describe('Meters', () => {
  it('listens from the first play, and Meters takes it off again for good', async () => {
    const media = document.createElement('video');
    const root = mountUi(Meters as never, { media });
    expect(ask).not.toHaveBeenCalled();
    media.dispatchEvent(new Event('play'));
    await vi.waitFor(() => expect(meter.listen).toHaveBeenCalled());

    toggle(root).click();
    flushSync();
    expect(meter.stop).toHaveBeenCalled();
    expect(toggle(root).getAttribute('aria-pressed')).toBe('false');
    expect(root.querySelector('[role="meter"]')).toBeNull();

    ask.mockClear();
    media.dispatchEvent(new Event('play'));
    expect(ask).not.toHaveBeenCalled();
    expect(localStorage.getItem('opencutroom:meters')).toBe('off');
  });
});
