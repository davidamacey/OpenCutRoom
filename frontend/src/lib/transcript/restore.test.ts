import {
  applyOps,
  clipEnd,
  expandCutEdits,
  Timeline,
  type MediaAsset,
  type TimelineOp,
  type Transcript,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { restoreSteps } from './restore.js';
import { mapWords } from './transcriptMap.js';

const FPS = 25;
const media = [
  { id: 'med_1', name: 'talk.mp4', kind: 'video', duration: 20 },
  { id: 'med_2', name: 'music.wav', kind: 'audio', duration: 60 },
] as unknown as MediaAsset[];

/** Twenty words, `w0` to `w19`, each half a second at the start of its second. */
const transcript = {
  id: 'trn_1',
  mediaId: 'med_1',
  segments: [
    {
      id: 'seg_1',
      start: 0,
      end: 20,
      text: '',
      words: Array.from({ length: 20 }, (_, i) => ({ text: `w${i}`, start: i, end: i + 0.5 })),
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

function timeline(...tracks: ReturnType<typeof clip>[][]) {
  return Timeline.parse({
    version: 'ver_1',
    projectId: 'prj_1',
    tracks: tracks.map((clips, i) => ({
      id: `trk_${i}`,
      name: `T${i}`,
      kind: i ? 'audio' : 'video',
      clips,
    })),
  });
}

/** What the words `from` to `to` give on `tl`, and the words the video says once the engine has run the steps. */
function restore(tl: Timeline, from: number, to: number) {
  const result = restoreSteps(tl, media, FPS, mapWords(transcript, tl, 'med_1'), { from, to });
  if (!result.steps) return { ...result, after: undefined, said: undefined };
  const ops = expandCutEdits(tl, media, FPS, result.steps).ops as TimelineOp[];
  const after = applyOps(tl, ops);
  const said = mapWords(transcript, after, 'med_1')
    .flatMap((w) => w.placements.map((p) => ({ text: w.word.text, at: p.start })))
    .sort((a, b) => a.at - b.at)
    .map((w) => w.text);
  return { ...result, after, said };
}

const names = (...numbers: number[]) => numbers.map((n) => `w${n}`);

describe('restoreSteps', () => {
  // w3 to w6 are cut out between the two clips.
  const cut = () => timeline([clip('a', 0, 0, 3), clip('b', 3, 7, 10)]);

  it('puts a whole cut back as one restored cut', () => {
    const { steps, description, said } = restore(cut(), 3, 6);
    expect(steps).toEqual([{ op: 'restoreCut', at: 3 }]);
    expect(description).toBe('Restore “w3 w4 w5 w6”');
    expect(said).toEqual(names(0, 1, 2, 3, 4, 5, 6, 7, 8, 9));
  });

  it('puts back only the chosen words of a longer cut', () => {
    expect(restore(cut(), 5, 5).said).toEqual(names(0, 1, 2, 5, 7, 8, 9));
    expect(restore(cut(), 3, 4).said).toEqual(names(0, 1, 2, 3, 4, 7, 8, 9));
    expect(restore(cut(), 6, 6).said).toEqual(names(0, 1, 2, 6, 7, 8, 9));
  });

  it('leaves no gap and starts the clips on whole frames', () => {
    const { after } = restore(cut(), 5, 5);
    const clips = after!.tracks[0].clips;
    for (const [i, c] of clips.entries()) {
      expect(c.timelineIn).toBeCloseTo(i ? clipEnd(clips[i - 1]) : 0, 6);
      expect((c.timelineIn * FPS) % 1).toBeCloseTo(0, 6);
    }
  });

  it('puts words back at several cuts chosen together, kept words in between untouched', () => {
    const tl = timeline([clip('a', 0, 0, 2), clip('b', 2, 4, 6), clip('c', 4, 9, 12)]);
    expect(restore(tl, 3, 7).said).toEqual(names(0, 1, 3, 4, 5, 6, 7, 9, 10, 11));
  });

  it('follows the speed of the clips either side', () => {
    const tl = timeline([clip('a', 0, 0, 4, { speed: 2 }), clip('b', 2, 8, 12, { speed: 2 })]);
    expect(restore(tl, 5, 6).said).toEqual(names(0, 1, 2, 3, 5, 6, 8, 9, 10, 11));
  });

  it('puts back words cut off the start and the end of the video', () => {
    const tl = timeline([clip('a', 0, 5, 10)]);
    expect(restore(tl, 4, 4).said).toEqual(names(4, 5, 6, 7, 8, 9));
    expect(restore(tl, 2, 2).said).toEqual(names(2, 5, 6, 7, 8, 9));
    expect(restore(tl, 10, 11).said).toEqual(names(5, 6, 7, 8, 9, 10, 11));
    expect(restore(tl, 12, 12).said).toEqual(names(5, 6, 7, 8, 9, 12));
  });

  it('keeps the sound cut with its picture in step', () => {
    const sound = [
      clip('m1', 0, 0, 3, { mediaId: 'med_2' }),
      clip('m2', 3, 7, 10, { mediaId: 'med_2' }),
    ];
    const { after } = restore(timeline([clip('a', 0, 0, 3), clip('b', 3, 7, 10)], sound), 4, 4);
    const spans = after!.tracks.map((t) =>
      t.clips.map((c) => [c.timelineIn, clipEnd(c)].map((n) => Math.round(n * FPS)))
    );
    expect(spans[1]).toEqual(spans[0]);
  });

  it('puts words back where they were cut, not beside a passage played early', () => {
    // A cold open: w15 and w16 play first, then the talk with w6 to w9 cut out.
    const tl = timeline([clip('open', 0, 15, 17), clip('a', 2, 0, 6), clip('b', 8, 10, 14)]);
    expect(restore(tl, 7, 7).said).toEqual(names(15, 16, 0, 1, 2, 3, 4, 5, 7, 10, 11, 12, 13));
  });

  it('measures an opening or closing cut on the talk, not on the clip shown above it', () => {
    const tl = timeline([clip('pic', 0, 20, 25, { mediaId: 'med_2' })], [clip('a', 0, 5, 10)]);
    expect(restore(tl, 4, 4).said).toEqual(names(4, 5, 6, 7, 8, 9));
    expect(restore(tl, 10, 10).said).toEqual(names(5, 6, 7, 8, 9, 10));
  });

  it('says why where music that starts with the video has nothing earlier to play', () => {
    const tl = timeline([clip('a', 0, 5, 10)], [clip('m', 0, 0, 5, { mediaId: 'med_2' })]);
    expect(restore(tl, 4, 4).problem).toMatch(/nothing more to play/);
  });

  it('says why where the video does not run on from the words to the same recording', () => {
    const other = timeline([
      clip('a', 0, 0, 3),
      clip('x', 3, 0, 2, { mediaId: 'med_2' }),
      clip('b', 5, 7, 10),
    ]);
    expect(restore(other, 4, 4).problem).toMatch(/source monitor/);
  });

  it('says why where something laid across the cut since stops it', () => {
    const under = timeline(
      [clip('a', 0, 0, 3), clip('b', 3, 7, 10)],
      [clip('m', 0, 0, 6, { mediaId: 'med_2' })]
    );
    expect(restore(under, 3, 6).problem).toMatch(/lies across/);
  });

  it('has nothing to restore in words the video plays', () => {
    expect(restore(cut(), 0, 2).problem).toMatch(/already/);
  });
});
