import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import type { MaskFrame } from '#lib/api/generated/types.gen.js';
import { maskPath } from './shape';

const answer = JSON.parse(
  readFileSync(
    fileURLToPath(
      new URL(
        '../../../../crates/cutroom-suite/tests/fixtures/masks/find_answer.json',
        import.meta.url
      )
    ),
    'utf-8'
  )
) as Pick<MaskFrame, 'objects'>;

describe('a mask as a path', () => {
  it('draws the contract’s example: columns 2 and 3, rows 1 and 2, of 8 by 4', () => {
    expect(maskPath(answer.objects[0]!.seen!.mask)).toBe(
      'M0.25 0.25H0.375V0.75H0.25ZM0.375 0.25H0.5V0.75H0.375Z'
    );
  });

  it('starts inside when the first count is 0', () => {
    expect(maskPath(answer.objects[1]!.seen!.mask)).toBe('M0 0H0.125V1H0Z');
  });

  it('breaks a run that goes on into the next column', () => {
    // 2 by 2: all but the first pixel.
    expect(maskPath({ width: 2, height: 2, counts: [1, 3] })).toBe(
      'M0 0.5H0.5V1H0ZM0.5 0H1V1H0.5Z'
    );
  });

  it('draws a wide mask from fewer, wider columns', () => {
    expect(maskPath({ width: 4, height: 1, counts: [0, 4] }, 2)).toBe(
      'M0 0H0.5V1H0ZM0.5 0H1V1H0.5Z'
    );
  });
});
