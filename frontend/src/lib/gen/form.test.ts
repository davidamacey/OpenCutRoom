import { describe, expect, it } from 'vitest';
import type { Timeline } from '@scarlet/timeline';
import { buildRequest, findGaps, frameAt, pickModel, pickSize, type GenForm } from './form.js';
import type { GenModel } from './types.js';

const model = (over: Partial<GenModel> = {}): GenModel => ({
  id: 'ltx',
  name: 'LTX',
  kind: 'video',
  capabilities: ['t2v', 'i2v'],
  available: true,
  state: 'ready',
  reason: null,
  summary: null,
  best_for: null,
  sizes: ['960x544', '544x960'],
  default_size: '960x544',
  default_seconds: 5,
  max_seconds: 10,
  ...over,
});

const form = (over: Partial<GenForm> = {}): GenForm => ({
  video: true,
  prompt: '  a dog  ',
  model: model(),
  size: '960x544',
  seconds: 4,
  frameTime: null,
  version: 'v7',
  enhance: false,
  branch: '9:16',
  target: { type: 'file' },
  ...over,
});

const clip = (id: string, timelineIn: number, sourceOut: number) =>
  ({ id, kind: 'media', mediaId: 'm', timelineIn, sourceIn: 0, sourceOut, speed: 1 }) as const;

describe('pickModel', () => {
  it('keeps the wanted model while available and falls back to the first usable one', () => {
    const list = [model({ id: 'a', available: false }), model({ id: 'b' }), model({ id: 'c' })];
    expect(pickModel(list, 'c')?.id).toBe('c');
    expect(pickModel(list, 'a')?.id).toBe('b');
    expect(pickModel([list[0]], '')).toBeNull();
  });
});

describe('pickSize', () => {
  it("matches the project's shape unless a size was chosen", () => {
    expect(pickSize(model(), '', 1080, 1920)).toBe('544x960');
    expect(pickSize(model(), '', 1920, 1080)).toBe('960x544');
    expect(pickSize(model(), '960x544', 1080, 1920)).toBe('960x544');
    expect(pickSize(model(), '12x12', 1000, 1000)).toBe('960x544');
  });
});

describe('findGaps', () => {
  it('finds the empty stretches of video tracks only', () => {
    const timeline = {
      tracks: [
        { id: 'V1', kind: 'video', clips: [clip('b', 7, 3), clip('a', 1, 3)] },
        { id: 'V2', kind: 'video', clips: [clip('c', 0, 2), clip('d', 2.2, 1)] },
        { id: 'A1', kind: 'audio', clips: [clip('e', 5, 1)] },
      ],
    } as unknown as Timeline;
    expect(findGaps(timeline)).toEqual([
      { track_id: 'V1', start: 0, end: 1 },
      { track_id: 'V1', start: 4, end: 7 },
    ]);
    expect(findGaps(null)).toEqual([]);
  });
});

describe('buildRequest', () => {
  it('sends words, model, size and length', () => {
    expect(buildRequest(form())).toEqual({
      video: true,
      params: {
        prompt: 'a dog',
        model: 'ltx',
        size: '960x544',
        enhance: false,
        seconds: 4,
        branch: '9:16',
      },
    });
  });

  it('sends the first frame only to a model that takes one', () => {
    expect(buildRequest(form({ frameTime: 2.5 })).params.from_frame).toEqual({
      version: 'v7',
      time: 2.5,
    });
    const textOnly = model({ capabilities: ['t2v'] });
    expect(
      buildRequest(form({ frameTime: 2.5, model: textOnly })).params.from_frame
    ).toBeUndefined();
  });

  it('takes the length from the gap, capped by the model, and leaves its frame to the server', () => {
    const gap = { track_id: 'V1', start: 4, end: 30 };
    const request = buildRequest(form({ frameTime: 1, target: { type: 'gap', gap } }));
    expect(request.params).toMatchObject({ gap, seconds: 10 });
    expect(request.params.from_frame).toBeUndefined();
  });

  it('sends no length or frame for a picture and names the clip of a take', () => {
    const picture = buildRequest(
      form({ video: false, frameTime: 1, target: { type: 'take', clipId: 'c1' } })
    );
    expect(picture.params).toMatchObject({ clip_id: 'c1' });
    expect(picture.params.seconds).toBeUndefined();
    expect(picture.params.from_frame).toBeUndefined();
  });
});

describe('frameAt', () => {
  it('does not slip on exact times', () => {
    expect(frameAt(3.96, 25)).toBe(99);
    expect(frameAt(-1, 25)).toBe(0);
  });
});
