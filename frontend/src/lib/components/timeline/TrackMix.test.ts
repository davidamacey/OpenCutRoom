// @vitest-environment jsdom
import { Timeline as TimelineSchema } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import TrackMix from './TrackMix.svelte';

/** A track's popover over a real controller, with an engine whose first save is answered by hand. */
function mountMix() {
  let answer = () => {};
  const engine = {
    proposeChangeSummary: vi
      .fn()
      .mockImplementationOnce(
        () => new Promise((resolve) => (answer = () => resolve({ change: { id: 'x' } })))
      )
      .mockResolvedValue({ change: { id: 'y' } }),
  };
  const tl = TimelineSchema.parse(timeline([track('v1', 'video', [media('a', 0, 10, 14)])]));
  const session = {
    projectId: 'p1',
    project: { id: 'p1', head: 'v1', settings: { fps: 30 }, media: [] },
    timeline: tl,
    selectedClipIds: [],
    refresh: vi.fn().mockResolvedValue(undefined),
  };
  const controller = new TimelineController(withPlace(session) as never, engine as never);
  const el = mountUi(TrackMix as never, { track: tl.tracks[0], controller });
  const set = (selector: string, value: string) => {
    const input = el.querySelector<HTMLInputElement>(selector)!;
    input.value = value;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
  };
  const patches = () => engine.proposeChangeSummary.mock.calls.map((call) => call[1].ops[0].patch);
  return { set, patches, answer: () => answer() };
}

describe('TrackMix', () => {
  it('saves a pan set while the level is still being saved', async () => {
    const { set, patches, answer } = mountMix();
    set('input[inputmode="decimal"]', '-6');
    await vi.waitFor(() => expect(patches()).toHaveLength(1));

    set('input[type="range"][min="-1"]', '0.5');
    expect(patches()).toHaveLength(1);
    answer();

    await vi.waitFor(() => expect(patches()).toHaveLength(2));
    expect(patches()[1]).toEqual({ pan: 0.5 });
  });
});
