import {
  applyOps,
  clipEnd,
  linkedPartners,
  sourceAt,
  Timeline,
  type MediaClip,
  type Transcript,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { groupByTrack, type HeardWord } from './heard.js';
import { moveSteps, paragraphStep } from './move.js';
import { paragraphs } from './paragraphs.js';
import { cutWords } from './transcriptMap.js';

const FPS = 25;

/** Sixteen words, `w0` to `w15`, each half a second at the start of its second. */
const transcript = {
  id: 'trn_1',
  mediaId: 'med_1',
  segments: [
    {
      id: 'seg_1',
      start: 0,
      end: 16,
      text: '',
      words: Array.from({ length: 16 }, (_, i) => ({ text: `w${i}`, start: i, end: i + 0.5 })),
    },
  ],
} as unknown as Transcript;

const clip = (id: string, timelineIn: number, sourceIn: number, sourceOut: number, more = {}) => ({
  id,
  kind: 'media',
  mediaId: 'med_1',
  timelineIn,
  sourceIn,
  sourceOut,
  ...more,
});
const silent = (id: string, timelineIn: number, sourceIn: number, sourceOut: number, more = {}) =>
  clip(id, timelineIn, sourceIn, sourceOut, { volume: 0, ...more });

interface TrackIn {
  kind?: string;
  name?: string;
  locked?: boolean;
  clips: unknown[];
}
const timeline = (tracks: TrackIn[], markers: unknown[] = []) =>
  Timeline.parse({
    version: 'ver_1',
    projectId: 'prj_1',
    markers,
    tracks: tracks.map((t, i) => ({ id: `trk_${i}`, name: `T${i}`, kind: 'video', ...t })),
  });

const wordsOf = (tl: Timeline): HeardWord[] => groupByTrack(cutWords(tl, [transcript]));
const said = (tl: Timeline) =>
  wordsOf(tl)
    .map((w) => w.word.text.slice(1))
    .join(' ');

/** Move the words `from` to `to` of what `tl` says to before its word `before`. */
function move(tl: Timeline, from: number, to: number, before: number) {
  const result = moveSteps(tl, FPS, wordsOf(tl), { from, to }, before);
  return { ...result, after: result.ops ? applyOps(tl, result.ops) : tl };
}

/** The second of its recording each track plays in the middle of each frame; captions by their text. */
function played(tl: Timeline) {
  return tl.tracks.map((track) =>
    Array.from({ length: 16 * FPS }, (_, frame) => {
      const t = (frame + 0.5) / FPS;
      const at = track.clips.find((c) => c.timelineIn <= t && t < clipEnd(c));
      if (!at) return null;
      if (at.kind === 'caption') return at.text;
      return Math.round(sourceAt(at as MediaClip, t) * 1000) / 1000;
    })
  );
}

describe('moveSteps', () => {
  const whole = () => timeline([{ clips: [clip('a', 0, 0, 8)] }]);

  it('moves words later and earlier, and the video keeps its length', () => {
    const later = move(whole(), 1, 2, 5);
    expect(said(later.after)).toBe('0 3 4 1 2 5 6 7');
    expect(later.description).toBe('Move “w1 w2”');
    expect(said(move(whole(), 5, 6, 1).after)).toBe('0 5 6 1 2 3 4 7');
    expect(said(move(whole(), 0, 1, 8).after)).toBe('2 3 4 5 6 7 0 1');
    const { clips } = later.after.tracks[0];
    clips.forEach((c, i) => expect(c.timelineIn).toBeCloseTo(i ? clipEnd(clips[i - 1]) : 0, 6));
    expect(clipEnd(clips.at(-1)!)).toBeCloseTo(8, 6);
  });

  it('does nothing when the words are dropped where they are', () => {
    for (const before of [1, 2, 3]) expect(move(whole(), 1, 2, before).ops).toEqual([]);
  });

  it('keeps picture and sound in step, frame for frame, whether linked or not', () => {
    for (const link of [{}, { link: 'lnk_1' }]) {
      const tl = timeline([
        { clips: [silent('v1', 0, 0, 3, link), silent('v2', 3, 5, 10, link)] },
        { kind: 'audio', clips: [clip('s1', 0, 0, 3, link), clip('s2', 3, 5, 10, link)] },
      ]);
      const { after } = move(tl, 1, 3, 6);
      expect(said(after)).toBe('0 6 7 1 2 5 8 9');
      const [picture, sound] = played(after);
      expect(sound).toEqual(picture);
    }
  });

  it('leaves every linked piece linked to the piece it plays with', () => {
    const link = { link: 'lnk_1' };
    const tl = timeline([
      { clips: [silent('v', 0, 0, 8, link)] },
      { kind: 'audio', clips: [clip('s', 0, 0, 8, link)] },
    ]);
    const { after } = move(tl, 1, 1, 6);
    expect(said(after)).toBe('0 2 3 4 5 1 6 7');
    for (const c of after.tracks[0].clips) {
      const [partner] = linkedPartners(after, c);
      expect([partner.clip.timelineIn, clipEnd(partner.clip)]).toEqual([c.timelineIn, clipEnd(c)]);
    }
  });

  it('takes captions along, and never shows one twice', () => {
    const word = (n: number) => ({ text: `w${n}`, start: n, end: n + 0.5 });
    const tl = timeline([
      { clips: [clip('a', 0, 0, 8)] },
      {
        kind: 'caption',
        clips: [
          // One timed by its words across the edge, one with none across the other edge.
          {
            id: 'c1',
            kind: 'caption',
            timelineIn: 0,
            timelineOut: 2.9,
            text: 'w0 w1 w2',
            words: [0, 1, 2].map(word),
          },
          { id: 'c2', kind: 'caption', timelineIn: 3, timelineOut: 4.9, text: 'plain' },
        ],
      },
    ]);
    // w1 to w3 go after w5: the edges are at 0.75 s, 3.75 s and 5.75 s.
    const { after } = move(tl, 1, 3, 6);
    expect(said(after)).toBe('0 4 5 1 2 3 6 7');
    const captions = after.tracks[1].clips.map((c) => c.kind === 'caption' && c.text);
    expect(captions).toEqual(['w0', 'plain', 'w1 w2']);
    const moved = after.tracks[1].clips[2];
    expect(moved.kind === 'caption' && moved.words?.[0].start).toBeCloseTo(
      wordsOf(after)[3].placements[0].start,
      6
    );
  });

  it('cuts at the clip’s edges, so footage nobody speaks over stays where it is', () => {
    const tl = timeline([
      { clips: [clip('a', 2, 0, 2), clip('x', 4, 0, 3, { mediaId: 'med_2' }), clip('b', 7, 4, 6)] },
    ]);
    const { after } = move(tl, 0, 1, 4);
    expect(after.tracks[0].clips.map((c) => [c.id, c.timelineIn])).toEqual([
      ['x', 2],
      ['b', 5],
      ['a', 7],
    ]);
  });

  it('moves a marker with its words', () => {
    const tl = timeline(
      [{ clips: [clip('a', 0, 0, 8)] }],
      [
        { id: 'm1', time: 1.2, text: 'on w1' },
        { id: 'm2', time: 3.2, text: 'on w3' },
        { id: 'm3', time: 7, text: 'after' },
      ]
    );
    const { after } = move(tl, 1, 2, 4);
    expect(said(after)).toBe('0 3 1 2 4 5 6 7');
    const at = (text: string) => after.markers.find((m) => m.text === text)!.time;
    const heard = (text: string) =>
      wordsOf(after).find((w) => w.word.text === text)!.placements[0].start;
    expect(at('on w1')).toBeCloseTo(heard('w1') + 0.2, 6);
    expect(at('on w3')).toBeCloseTo(heard('w3') + 0.2, 6);
    expect(at('after')).toBe(7);
  });

  it('straightens a crossfade at the edge instead of cutting through it', () => {
    const tl = timeline([
      {
        clips: [
          clip('a', 0, 0, 3.8, { audioFadeOut: 0.2 }),
          clip('b', 3.6, 5.6, 9, { audioFadeIn: 0.2 }),
        ],
      },
    ]);
    expect(said(tl)).toBe('0 1 2 3 6 7 8');
    const { after } = move(tl, 0, 3, 7);
    expect(said(after)).toBe('6 7 8 0 1 2 3');
    const { clips } = after.tracks[0];
    expect(clips).toHaveLength(2);
    expect(clips[1].timelineIn).toBeCloseTo(clipEnd(clips[0]), 6);
  });

  it('moved back, plays every frame as before', () => {
    const tl = timeline([
      { clips: [silent('v1', 0, 0, 3), silent('v2', 3, 5, 10)] },
      { kind: 'audio', clips: [clip('s1', 0, 0, 3), clip('s2', 3, 5, 10)] },
    ]);
    const { after } = move(tl, 1, 3, 6);
    expect(played(after)).not.toEqual(played(tl));
    expect(played(move(after, 3, 5, 1).after)).toEqual(played(tl));
  });

  it('refuses where a locked track plays there, and only there', () => {
    const music = (timelineIn: number) =>
      timeline([
        { clips: [clip('a', 0, 0, 8)] },
        { kind: 'audio', locked: true, clips: [clip('m', timelineIn, 0, 1, { mediaId: 'med_2' })] },
      ]);
    expect(move(music(2), 1, 2, 5).problem).toBe('T1 is locked: unlock it to edit its clips.');
    expect(said(move(music(7), 1, 2, 5).after)).toBe('0 3 4 1 2 5 6 7');
  });

  it('leaves a music bed where it is: not cut, not moved, and its lock is no bar', () => {
    const tl = timeline([
      { clips: [clip('a', 0, 0, 8)] },
      { kind: 'audio', name: 'Music', locked: true, clips: [clip('m', 0, 0, 8, { mediaId: 's' })] },
      // A second song that comes in partway.
      { kind: 'audio', name: 'music 2', clips: [clip('n', 2, 0, 3, { mediaId: 't' })] },
    ]);
    const { after, problem } = move(tl, 1, 2, 5);
    expect(problem).toBeUndefined();
    expect(said(after)).toBe('0 3 4 1 2 5 6 7');
    expect(after.tracks[1].clips).toEqual(tl.tracks[1].clips);
    expect(after.tracks[2].clips).toEqual(tl.tracks[2].clips);
  });

  it('leaves in place wordless sound that plays under both places, whatever its track is called', () => {
    const tl = timeline([
      { clips: [clip('a', 0, 0, 8)] },
      { kind: 'audio', clips: [clip('m', 0, 0, 16, { mediaId: 's' })] },
    ]);
    const { after } = move(tl, 1, 2, 5);
    expect(after.tracks[1].clips).toEqual(tl.tracks[1].clips);
  });

  it('still moves a short sound, a linked one and a music track whose words were chosen', () => {
    const tl = timeline([
      { clips: [clip('a', 0, 0, 8)] },
      { kind: 'audio', clips: [clip('whoosh', 1, 0, 1, { mediaId: 's' })] },
    ]);
    expect(move(tl, 1, 2, 5).after.tracks[1].clips[0].timelineIn).toBeCloseTo(3, 1);
    const sung = timeline([{ kind: 'audio', name: 'Music', clips: [clip('a', 0, 0, 8)] }]);
    expect(said(move(sung, 1, 2, 5).after)).toBe('0 3 4 1 2 5 6 7');
  });

  it('refuses words two overlapping clips share, and a place among them', () => {
    const otherTrack = timeline([
      { clips: [clip('a', 0, 0, 4), clip('c', 4, 12, 14)] },
      { clips: [clip('b', 1, 8, 10)] },
    ]);
    expect(move(otherTrack, 0, 1, 8).problem).toMatch(/speaks at the same time/);
    // w12, which nobody speaks over, to between the two voices.
    expect(move(otherTrack, 6, 6, 4).problem).toMatch(/speak at the same time/);
    const sameTrack = timeline([
      { clips: [clip('a', 0, 0, 4), clip('b', 1.6, 8, 10), clip('c', 5, 12, 14)] },
    ]);
    expect(move(sameTrack, 0, 3, 8).problem).toMatch(/speaks at the same time/);
  });
});

describe('paragraphStep', () => {
  // Pauses of two seconds or more in the recording make three paragraphs: w0 w1, w5 w6, w10 w11.
  const tl = timeline([{ clips: [clip('a', 0, 0, 2), clip('b', 2, 5, 7), clip('c', 4, 10, 12)] }]);
  const read = paragraphs(wordsOf(tl));

  it('moves the whole paragraph of the chosen word past its neighbour', () => {
    expect(paragraphStep(read, { from: 2, to: 2 }, -1)).toEqual({
      span: { from: 2, to: 3 },
      before: 0,
    });
    expect(paragraphStep(read, { from: 3, to: 3 }, 1)).toEqual({
      span: { from: 2, to: 3 },
      before: 6,
    });
    expect(paragraphStep(read, { from: 3, to: 1 }, 1)).toEqual({
      span: { from: 0, to: 3 },
      before: 6,
    });
  });

  it('has nowhere to go past the first and the last', () => {
    expect(paragraphStep(read, { from: 0, to: 0 }, -1)).toBeNull();
    expect(paragraphStep(read, { from: 5, to: 5 }, 1)).toBeNull();
  });

  it('finds a moved paragraph still one of its own', () => {
    const { after } = move(tl, 2, 3, 0);
    const now = paragraphs(wordsOf(after)).map((p) => p.words.map((w) => w.word.text).join(' '));
    expect(now).toEqual(['w5 w6', 'w0 w1', 'w10 w11']);
  });
});
