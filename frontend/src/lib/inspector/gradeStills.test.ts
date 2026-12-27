// @vitest-environment jsdom
import { Effect } from '@scarlet/timeline';
import { beforeEach, describe, expect, it } from 'vitest';
import { addStill, MAX_STILLS, readStills, removeStill, type Still } from './gradeStills';

const grade = Effect.parse({ type: 'grade', params: { exposure: 0.5 } });
const still = (id: string): Still => ({
  id,
  time: 4,
  mediaId: 'm1',
  grades: [grade],
  jpeg: 'QUJD',
});

beforeEach(() => localStorage.clear());

describe('stills', () => {
  it('keeps each project’s own, newest first, up to a limit', () => {
    for (let i = 0; i < MAX_STILLS + 3; i++) addStill('p1', still(`s${i}`));
    const kept = readStills('p1');
    expect(kept).toHaveLength(MAX_STILLS);
    expect(kept[0]).toEqual(still(`s${MAX_STILLS + 2}`));
    expect(readStills('p2')).toEqual([]);
    expect(removeStill('p1', kept[0]!.id)).toHaveLength(MAX_STILLS - 1);
    expect(readStills('p1')[0]!.id).toBe(`s${MAX_STILLS + 1}`);
  });

  it('leaves out what it cannot read back as a grade and a picture', () => {
    localStorage.setItem(
      'cutroom.grade.stills.p1',
      JSON.stringify([
        still('good'),
        { ...still('bad grade'), grades: [{ type: 'grade', params: { exposure: 40 } }] },
        { ...still('not a grade'), grades: [{ type: 'blur', params: {} }] },
        { ...still('no grade'), grades: [] },
        { ...still('not a picture'), jpeg: 'x" onerror="alert(1)' },
        null,
      ])
    );
    expect(readStills('p1').map((s) => s.id)).toEqual(['good']);
    localStorage.setItem('cutroom.grade.stills.p1', '{not json');
    expect(readStills('p1')).toEqual([]);
  });
});
