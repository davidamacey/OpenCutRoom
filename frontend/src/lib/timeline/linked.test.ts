import { describe, expect, it } from 'vitest';
import { expandWithLinkedClips, linkedClipIds } from './linked';
import { FPS, caption, media, timeline, track } from './testFixtures';

const tl = timeline([
  track('v1', 'video', [media('a', 1, 10, 14), media('b', 8, 0, 2, { mediaId: 'm2' })]),
  track('a1', 'audio', [
    // The same footage in sync with `a`, starting half a second before it (a J cut).
    media('a_audio', 0.5, 9.5, 14),
    // The same recording, out of sync.
    media('x', 5, 0, 1),
  ]),
  track('v2', 'video', [media('copy', 1, 10, 14)]),
  track('c1', 'caption', [caption('c', 1, 5)]),
]);

describe('linked clips', () => {
  it('links a picture and the sound of the same recording in sync with it', () => {
    expect(linkedClipIds('a_audio', tl, FPS).sort()).toEqual(['a', 'copy']);
  });

  it('follows a link through another clip, and never links two pictures directly', () => {
    expect(linkedClipIds('a', tl, FPS).sort()).toEqual(['a_audio', 'copy']);
    const pictures = timeline([tl.tracks[0], tl.tracks[2]]);
    expect(linkedClipIds('a', pictures, FPS)).toEqual([]);
  });

  it('does not link sound out of sync, other recordings or captions', () => {
    expect(linkedClipIds('x', tl, FPS)).toEqual([]);
    expect(linkedClipIds('b', tl, FPS)).toEqual([]);
    expect(linkedClipIds('c', tl, FPS)).toEqual([]);
  });

  it('expands a selection through every link', () => {
    expect([...expandWithLinkedClips(['a', 'b'], tl, FPS)].sort()).toEqual([
      'a',
      'a_audio',
      'b',
      'copy',
    ]);
  });

  it('drops an id that is on no track', () => {
    expect([...expandWithLinkedClips(['gone'], tl, FPS)]).toEqual([]);
  });
});
