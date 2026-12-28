// @vitest-environment jsdom
// The phone-format guides over the programme, and the word when a caption leaves them.
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { caption, timeline, track } from '#lib/timeline/testFixtures.js';
import SafeZones from './SafeZones.svelte';

const fake = vi.hoisted(() => ({ session: null as unknown as Record<string, unknown> }));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => withPlace(fake.session) }));

const tl = timeline([
  track('c1', 'caption', [caption('a', 0, 2, 'low'), caption('b', 2, 4, 'low too')]),
]);

function open(cut = tl) {
  fake.session = {
    project: { settings: { fps: 30, width: 1080, height: 1920 } },
    timeline: cut,
    playhead: 1,
  };
  return mountUi(SafeZones as never);
}

function choose(view: HTMLElement, value: string) {
  const select = view.querySelector('select')!;
  select.value = value;
  select.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
}

beforeEach(() => {
  HTMLCanvasElement.prototype.getContext = vi.fn().mockReturnValue(null);
});

describe('safe zones', () => {
  it('is off until a format is chosen', () => {
    const view = open();
    expect(view.querySelector('select')!.getAttribute('aria-label')).toBe('Safe zones');
    expect(view.querySelector('svg')).toBeNull();
    expect(view.querySelector('[role="status"]')).toBeNull();
  });

  it('draws the frame and its safe area in the picture’s own pixels', () => {
    const view = open();
    choose(view, '9:16');
    const svg = view.querySelector('svg')!;
    expect(svg.getAttribute('viewBox')).toBe('0 0 1080 1920');
    expect(svg.getAttribute('aria-label')).toBe('9:16 safe area');
    expect(svg.querySelector('[data-zone="safe"]')).not.toBeNull();
  });

  it('counts the captions that leave it and outlines the one showing', () => {
    const view = open();
    choose(view, '9:16');
    expect(view.querySelector('[role="status"]')!.textContent?.trim()).toBe(
      '2 captions leave the 9:16 safe area'
    );
    expect(view.querySelectorAll('[data-zone="caption"]')).toHaveLength(1);
  });

  it('says nothing when every caption fits', () => {
    const view = open(timeline([track('c1', 'caption', [])]));
    choose(view, '1:1');
    expect(view.querySelector('[role="status"]')).toBeNull();
  });
});
