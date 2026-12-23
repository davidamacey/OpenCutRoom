// @vitest-environment jsdom
// What a change to the view wakes in the components drawing it (effects need the browser build and a DOM).
import type { Project, Timeline } from '@scarlet/timeline';
import { describe, expect, it, vi } from 'vitest';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import { watch } from '#lib/test/watch.svelte.js';
import { TimelineController, type ControllerEngine } from './controller.svelte';
import { FPS, media, timeline, track } from './testFixtures';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));

const tl: Timeline = timeline([track('v1', 'video', [media('a', 0, 10, 14)])]);

function setup(): TimelineController {
  const session = {
    projectId: 'p1',
    project: { id: 'p1', head: 'v1', settings: { fps: FPS }, media: [] } as unknown as Project,
    timeline: tl,
    playhead: 0,
    selectedClipIds: [] as string[],
    range: null,
  };
  return new TimelineController(session as unknown as EditorSession, {} as ControllerEngine);
}

describe('the drawn window', () => {
  it('wakes nothing on a scroll of a few pixels, so the lanes are not filtered again', () => {
    const controller = setup();
    controller.viewWidth = 800;
    controller.scrollLeft = 1030;
    const drawn = watch(() => controller.visible);
    for (let px = 1031; px < 1050; px++) controller.scrollLeft = px;
    expect(drawn.runs()).toBe(1);
    controller.scrollLeft = 2000;
    expect(drawn.runs()).toBe(2);
    drawn.stop();
  });
});
