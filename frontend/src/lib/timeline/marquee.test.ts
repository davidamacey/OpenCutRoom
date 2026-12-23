import { describe, expect, it } from 'vitest';
import { clipsInBox } from './marquee';
import { media, timeline, track } from './testFixtures';

const tl = timeline([
  track('v1', 'video', [media('a', 0, 0, 4), media('b', 6, 0, 2)]),
  track('a1', 'audio', [media('s', 0, 0, 10)]),
  { ...track('a2', 'audio', [media('l', 0, 0, 10)]), locked: true },
]);

describe('clipsInBox', () => {
  it('takes the clips of the lanes crossed whose time the box overlaps', () => {
    expect(clipsInBox(tl, ['v1'], 3, 7)).toEqual(['a', 'b']);
    expect(clipsInBox(tl, ['v1'], 4, 6)).toEqual([]);
    expect(clipsInBox(tl, ['v1', 'a1'], 4.5, 5)).toEqual(['s']);
  });

  it('leaves a locked track’s clips out', () => {
    expect(clipsInBox(tl, ['a1', 'a2'], 0, 1)).toEqual(['s']);
  });
});
