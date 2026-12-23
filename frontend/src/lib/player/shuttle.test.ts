import { describe, expect, it } from 'vitest';
import { shuttle, STOPPED } from './shuttle.js';

describe('shuttle', () => {
  it('speeds up on each press in one direction, to four times', () => {
    let s = shuttle(STOPPED, 'l');
    expect(s).toEqual({ direction: 1, rate: 1 });
    s = shuttle(s, 'l');
    expect(s).toEqual({ direction: 1, rate: 2 });
    expect(shuttle(shuttle(s, 'l'), 'l')).toEqual({ direction: 1, rate: 4 });
  });

  it('starts again at normal speed when the direction turns', () => {
    expect(shuttle({ direction: 1, rate: 4 }, 'j')).toEqual({ direction: -1, rate: 1 });
    expect(shuttle({ direction: -1, rate: 2 }, 'j')).toEqual({ direction: -1, rate: 4 });
  });

  it('stops on K', () => {
    expect(shuttle({ direction: -1, rate: 4 }, 'k')).toEqual(STOPPED);
  });
});
