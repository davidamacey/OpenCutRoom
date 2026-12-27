// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Gesture } from '#lib/timeline/drag.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { mountUi } from '#lib/test/mountUi.js';
import { reactive } from '#lib/test/watch.svelte.js';
import TrimView from './TrimView.svelte';

const base = timeline([track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24)])]);
const state = vi.hoisted(() => ({ controller: undefined as unknown }));
vi.mock('#lib/editor/session.svelte.js', () => ({
  editorSession: () => ({ project: { settings: { fps: 30 } } }),
}));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => state.controller }));
vi.mock('#lib/engine/client.js', () => ({
  engine: { frameUrl: (id: string, t: number) => `/frame/${id}?t=${t}` },
}));

describe('TrimView', () => {
  it('asks for one frame a side at a time, then the newest one wanted', () => {
    const controller = reactive({
      base,
      preview: null as typeof base | null,
      gesture: null as Gesture | null,
    });
    state.controller = controller;
    const root = mountUi(TrimView as never);
    const sources = () => [...root.querySelectorAll('img')].map((i) => i.getAttribute('src'));
    expect(root.querySelector('[data-testid="trim-view"]')).toBeNull();

    controller.gesture = { tool: 'roll', zone: 'tail', clipId: 'a', ids: ['a'] };
    flushSync();
    const [out, into] = sources();
    expect(into).toBe('/frame/m1?t=20');

    for (const at of [4.5, 5]) {
      controller.preview = timeline([
        track('v1', 'video', [media('a', 0, 10, 10 + at), media('b', at, 16 + at, 24)]),
      ]);
      flushSync();
    }
    expect(sources()).toEqual([out, into]);

    root.querySelectorAll('img').forEach((image) => image.dispatchEvent(new Event('load')));
    flushSync();
    expect(sources()).toEqual(['/frame/m1?t=14.967', '/frame/m1?t=21']);

    controller.gesture = null;
    flushSync();
    expect(root.querySelector('[data-testid="trim-view"]')).toBeNull();
  });
});
