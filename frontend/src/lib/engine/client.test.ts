// @vitest-environment jsdom
import { ScarletApiError } from '@scarlet/shared';
import { describe, expect, it } from 'vitest';
import { engineError } from './client.js';

describe('engineError', () => {
  it('says an edit refusal in plain words and keeps the engine’s text for the rest', () => {
    const refusal = new ScarletApiError(400, 'gain_out_of_range', 'ops[0].patch.volume: too big');
    expect(engineError(refusal)).toContain('+24 dB');
    expect(engineError(new ScarletApiError(409, 'transcript_aligning', 'x'))).toContain(
      'Try again'
    );
    expect(engineError(new ScarletApiError(404, 'not_found', 'No such clip.'))).toBe(
      'No such clip.'
    );
    expect(engineError(null)).toBe('The engine did not answer.');
  });
});
