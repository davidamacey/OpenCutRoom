// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import SourceMonitor from './SourceMonitor.svelte';

const session = vi.hoisted(() => ({
  project: {
    settings: { fps: 30 },
    media: [
      { id: 'v', name: 'talk.mp4', kind: 'video', duration: 10 },
      { id: 'a', name: 'song.wav', kind: 'audio', duration: 10 },
    ],
  },
  sourceMediaId: 'v',
  sourceFocused: true,
  source: { time: 0, marksOf: () => ({}), onSeek: () => () => {} },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => session }));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => ({ run: vi.fn() }) }));
vi.mock('#lib/engine/client.js', () => ({
  engine: { mediaFileUrl: (id: string, proxy: boolean) => `/media/${id}?proxy=${proxy}` },
}));

describe('SourceMonitor', () => {
  it.each([
    ['v', 'video'],
    ['a', 'audio'],
  ])('says so when neither copy of %s plays', (mediaId, tag) => {
    const target = mountUi(SourceMonitor as never, { mediaId });
    const fail = () => {
      target.querySelector(tag)!.dispatchEvent(new Event('error'));
      flushSync();
    };
    fail();
    expect(target.querySelector(tag)!.getAttribute('src')).toBe(`/media/${mediaId}?proxy=false`);
    expect(target.querySelector('[role="alert"]')).toBeNull();
    fail();
    expect(target.querySelector('[role="alert"]')?.textContent).toContain('cannot be played');
  });
});
