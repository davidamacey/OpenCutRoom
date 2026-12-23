import { describe, expect, it } from 'vitest';
import { applyOps } from '@scarlet/timeline';
import { apartFrom, detachSoundOps, linkGroup, toggleLinkOps } from './linked';
import { asset, assets, media, timeline, track } from './testFixtures';

describe('the engine link', () => {
  const shot = timeline([
    track('v1', 'video', [media('p', 0, 10, 14, { link: 'L' })]),
    // Out of sync, so only the stored link joins it.
    track('a1', 'audio', [media('s', 1, 0, 4, { mediaId: 'other', link: 'L' })]),
  ]);

  it('selects the clips that share a link', () => {
    expect(linkGroup('p', shot)).toEqual(['p', 's']);
  });

  it('links clips on two tracks or more, and unlinks a selection that has a link', () => {
    const loose = timeline([
      track('v1', 'video', [media('p', 0, 10, 14)]),
      track('a1', 'audio', [media('s', 0, 0, 4, { mediaId: 'other' })]),
    ]);
    const link = toggleLinkOps(loose, ['p', 's']);
    expect(link.map((o) => o.op)).toEqual(['updateClip', 'updateClip']);
    const linked = applyOps(loose, link);
    const [p, s] = linked.tracks.map((t) => t.clips[0]);
    expect(p.link).toBeTruthy();
    expect(s.link).toBe(p.link);
    expect(toggleLinkOps(loose, ['p'])).toEqual([]);
    expect(toggleLinkOps(shot, ['p', 's'])).toEqual([
      { op: 'updateClip', clipId: 'p', patch: { link: null } },
      { op: 'updateClip', clipId: 's', patch: { link: null } },
    ]);
  });

  it('wraps an edit of one side in an unlink and a link of the other', () => {
    const move = [{ op: 'moveClip' as const, clipId: 'p', timelineIn: 2 }];
    expect(apartFrom(shot, ['p'], move)).toEqual([
      { op: 'updateClip', clipId: 's', patch: { link: null } },
      ...move,
      { op: 'updateClip', clipId: 's', patch: { link: 'L' } },
    ]);
    expect(apartFrom(shot, ['p', 's'], move)).toEqual(move);
    expect(apartFrom(shot, ['p'], [])).toEqual([]);
    const out = applyOps(shot, apartFrom(shot, ['p'], move));
    expect(out.tracks[1].clips[0]).toMatchObject({ timelineIn: 1, link: 'L' });
  });
});

describe('detachSoundOps', () => {
  const MEDIA = assets(asset('m1', 100), asset('still', 0, 'image'));
  const tl = timeline([
    track('v1', 'video', [media('p', 2, 10, 14), media('q', 6, 0, 4, { mediaId: 'still' })]),
    track('a1', 'audio', [media('bed', 0, 0, 3)]),
  ]);

  it('puts the sound on an audio track free there, linked, and silences the picture', () => {
    const ops = detachSoundOps(tl, 'p', MEDIA);
    const out = applyOps(tl, ops);
    const picture = out.tracks[0].clips[0];
    const sound = out.tracks
      .flatMap((t) => (t.kind === 'audio' ? t.clips : []))
      .find((c) => c.id !== 'bed')!;
    expect(picture).toMatchObject({ id: 'p', volume: 0 });
    expect(sound).toMatchObject({ timelineIn: 2, sourceIn: 10, sourceOut: 14, volume: 1 });
    expect(sound.link).toBe(picture.link);
    // The bed is in the way on a1.
    expect(ops[0]).toMatchObject({ op: 'addTrack', track: { kind: 'audio', name: 'A2' } });
  });

  it('has nothing to detach from a still, a silent clip or a clip already linked', () => {
    expect(detachSoundOps(tl, 'q', MEDIA)).toEqual([]);
    const quiet = timeline([track('v1', 'video', [media('p', 2, 10, 14, { volume: 0 })])]);
    expect(detachSoundOps(quiet, 'p', MEDIA)).toEqual([]);
    const shot = timeline([
      track('v1', 'video', [media('p', 0, 10, 14, { link: 'L' })]),
      track('a1', 'audio', [media('s', 0, 10, 14, { link: 'L' })]),
    ]);
    expect(detachSoundOps(shot, 'p', MEDIA)).toEqual([]);
  });
});
