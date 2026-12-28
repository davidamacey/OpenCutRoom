import { describe, expect, it } from 'vitest';
import {
  markedTimes,
  promptAt,
  subjectsAt,
  withBox,
  withoutLast,
  withoutTime,
  withPoint,
  withPrompt,
  withWords,
  type Marks,
} from './marks';

const box = { x1: 0, y1: 0, x2: 0.5, y2: 0.5 };
const keep = { x: 0.5, y: 0.5, keep: true };
const leave = { x: 0.8, y: 0.5, keep: false };

describe('marks', () => {
  it('keep one prompt a frame, the earliest first, whatever order they are made in', () => {
    let marks: Marks = withPrompt([], 1, 900, { points: [keep] });
    marks = withPrompt(marks, 2, 500, { text: 'the dog' });
    marks = withPrompt(marks, 1, 100, { box });
    marks = withPrompt(marks, 1, 900, withPoint(promptAt(marks, 1, 900), leave));
    marks = withPrompt(marks, 1, 100, { box });
    expect(marks).toEqual([
      {
        object: 1,
        prompts: [
          { time_us: 100, prompt: { box } },
          { time_us: 900, prompt: { points: [keep, leave] } },
        ],
      },
      { object: 2, prompts: [{ time_us: 500, prompt: { text: 'the dog' } }] },
    ]);
    expect(markedTimes(marks)).toEqual([100, 500, 900]);
    expect(withoutTime(marks, 500).map((s) => s.object)).toEqual([1]);
  });

  it('take back the last click first, then the box, then the words', () => {
    let prompt = withWords(withBox({ points: [keep, leave] }, box), ' the dog ');
    prompt = withoutLast(prompt);
    expect(prompt).toEqual({ points: [keep], box, text: 'the dog' });
    prompt = withoutLast(withoutLast(prompt));
    expect(prompt).toMatchObject({ points: [], text: 'the dog' });
    expect(withPrompt([{ object: 1, prompts: [] }], 1, 5, withoutLast(prompt))).toEqual([]);
  });

  it('ask for a frame only the subjects it says something of', () => {
    const marks = withPrompt(withPrompt([], 1, 5, { points: [leave] }), 2, 5, { box });
    expect(subjectsAt(marks, 5)).toEqual([{ object: 2, prompt: { box } }]);
    expect(subjectsAt(marks, 6)).toEqual([]);
  });
});
