import { applyOps, Timeline, type CaptionClip } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { asset, assets, caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import {
  captionTarget,
  captionTextOps,
  splitColor,
  styleAt,
  styleOps,
  withAlpha,
} from './captions';
import { fillScale } from './frame';
import { selectedMedia, targetClip } from './targets';

const tl = Timeline.parse(
  timeline([
    track('v1', 'video', [media('pic', 0, 0, 4), media('still', 4, 0, 2, { mediaId: 'img' })]),
    track('a1', 'audio', [media('snd', 0, 0, 4)]),
    track('c1', 'caption', [caption('cap', 1, 2, 'hello')]),
  ])
);
const library = assets(asset('m1', 100), asset('img', 0, 'image'));

describe('which clip a section edits', () => {
  const selected = selectedMedia(tl, ['still', 'snd', 'pic', 'cap']);

  it('takes the sound track for sound and the video track for picture', () => {
    expect(targetClip(selected, 'sound', library, null)?.clip.id).toBe('snd');
    expect(targetClip(selected, 'picture', library, null)?.clip.id).toBe('pic');
  });

  it('takes the picked clip only where the section fits it', () => {
    expect(targetClip(selected, 'picture', library, 'still')?.clip.id).toBe('still');
    expect(targetClip(selected, 'sound', library, 'still')?.clip.id).toBe('snd');
    expect(targetClip(selected, 'picture', library, 'snd')?.clip.id).toBe('pic');
  });

  it('has none when nothing fits', () => {
    expect(targetClip(selectedMedia(tl, ['still']), 'sound', library, null)).toBeNull();
  });
});

describe('captions', () => {
  const target = captionTarget(tl, ['cap']);

  it('styles the video, the track or one caption', () => {
    let next = applyOps(tl, styleOps(target, 'video', { color: '#FF0000', fontSize: 0.1 }));
    next = applyOps(next, styleOps(captionTarget(next, ['cap']), 'track', { color: '#00FF00' }));
    next = applyOps(next, styleOps(captionTarget(next, ['cap']), 'caption', { uppercase: true }));
    const now = captionTarget(next, ['cap']);
    expect(styleAt(next, now, 'video').color).toBe('#FF0000');
    expect(styleAt(next, now, 'track')).toMatchObject({ color: '#00FF00', uppercase: false });
    expect(styleAt(next, now, 'caption')).toMatchObject({
      color: '#00FF00',
      fontSize: 0.1,
      uppercase: true,
    });
  });

  it('falls back to the first caption track and edits no caption', () => {
    const none = captionTarget(tl, []);
    expect([none.track?.id, none.clip]).toEqual(['c1', null]);
    expect(styleOps(none, 'caption', { uppercase: true })).toEqual([]);
  });

  it('rewrites words, dropping the old timings, and refuses an empty caption', () => {
    const timed = Timeline.parse(tl);
    (timed.tracks[2]!.clips[0] as CaptionClip).words = [{ text: 'hello', start: 1, end: 2 }];
    const next = applyOps(timed, captionTextOps(timed, 'cap', 'goodbye'));
    expect(next.tracks[2]!.clips[0]).toMatchObject({ text: 'goodbye', words: [] });
    expect(captionTextOps(timed, 'cap', '  ')).toEqual([]);
  });

  it('writes and reads colours with the opacity last', () => {
    expect(withAlpha('#000000', 0.7)).toBe('#000000B3');
    expect(withAlpha('#ff8800', 1)).toBe('#FF8800');
    expect(splitColor('#000000B3', '#ffffff').rgb).toBe('#000000');
    expect(splitColor('#000000B3', '#ffffff').opacity).toBeCloseTo(0.7, 2);
    expect(splitColor(undefined, '#123456')).toEqual({ rgb: '#123456', opacity: 0 });
  });
});

describe('filling the frame', () => {
  const crop = { cropLeft: 0, cropRight: 0, cropTop: 0, cropBottom: 0 };

  it('scales a wide source to cover a tall canvas', () => {
    const tall = { width: 1080, height: 1920 };
    expect(fillScale(tall, { width: 1920, height: 1080 }, crop)).toBe(3.161);
    expect(fillScale(tall, { width: 1080, height: 1920 }, crop)).toBe(1);
  });

  it('has no answer without the source’s size', () => {
    expect(fillScale({ width: 1080, height: 1080 }, {}, crop)).toBeUndefined();
  });
});
