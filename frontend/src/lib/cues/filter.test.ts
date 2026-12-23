import { describe, expect, it } from 'vitest';
import type { Timeline } from '@scarlet/timeline';
import { defaultFilter, filterCues, placeCues, slotNote, type Cue } from './filter.js';

const cue = (over: Partial<Cue>): Cue => ({
  kind: 'event',
  code: 'laughter',
  start: 10,
  end: 12,
  score: 0.8,
  origin: 'model',
  ...over,
});

describe('filterCues', () => {
  it('keeps the chosen kinds above the score, and a person’s cue whatever its score', () => {
    const cues = [
      cue({}),
      cue({ kind: 'delivery', code: 'fast', score: null }),
      cue({ score: 0.2 }),
      cue({ score: 0.1, origin: 'person' }),
      cue({ kind: 'emotion', code: 'happy', score: 0.9 }),
    ];
    const filter = { ...defaultFilter(), minScore: 0.5 };
    expect(filterCues(cues, filter).map((c) => c.code)).toEqual([
      'laughter',
      'fast',
      'laughter',
      'happy',
    ]);
    filter.kinds = ['delivery'];
    expect(filterCues(cues, filter).map((c) => c.code)).toEqual(['fast']);
  });

  it('starts with every kind and no score floor', () => {
    expect(defaultFilter()).toEqual({
      kinds: ['event', 'delivery', 'emotion', 'language'],
      minScore: 0,
    });
  });
});

describe('placeCues', () => {
  const timeline = {
    tracks: [
      {
        id: 'a1',
        kind: 'audio',
        name: 'A1',
        clips: [
          {
            id: 'c1',
            kind: 'media',
            mediaId: 'm1',
            timelineIn: 100,
            sourceIn: 5,
            sourceOut: 15,
            speed: 1,
          },
          {
            id: 'c2',
            kind: 'media',
            mediaId: 'm2',
            timelineIn: 0,
            sourceIn: 0,
            sourceOut: 50,
            speed: 1,
          },
        ],
      },
    ],
  } as unknown as Timeline;

  it('puts a cue where the clips that keep it play, and drops what is cut', () => {
    const placed = placeCues(
      [cue({ start: 10, end: 12 }), cue({ start: 30, end: 31 })],
      timeline,
      'm1'
    );
    expect(placed).toHaveLength(1);
    expect(placed[0]).toMatchObject({ clipId: 'c1', start: 105, end: 107 });
  });

  it('clips a cue to the part the clip keeps', () => {
    const placed = placeCues([cue({ start: 3, end: 6 })], timeline, 'm1');
    expect(placed[0]).toMatchObject({ start: 100, end: 101 });
  });
});

describe('slotNote', () => {
  it('says which parts have nothing and why, as text', () => {
    expect(
      slotNote([
        { slot: 'events', state: 'done', reason: null },
        { slot: 'affect', state: 'skipped', reason: 'switched_off' },
        { slot: 'quality', state: 'failed', reason: null },
      ])
    ).toBe('affect: skipped (switched off); quality: failed');
  });
});
