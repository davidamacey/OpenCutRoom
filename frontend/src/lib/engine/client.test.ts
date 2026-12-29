// @vitest-environment jsdom
import { ScarletApiError } from '@scarlet/shared';
import { OpError } from '@scarlet/timeline';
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

describe('engineError: no engine wording reaches the editor', () => {
  const api = (status: number, code: string, message: string) =>
    new ScarletApiError(status, code, message);
  const locked = 'track v1 is locked: unlock it, or leave it out of the edit (trackIds)';

  it('names a locked track as the editor knows it', () => {
    expect(engineError(api(400, 'invalid_ops', locked))).toBe(
      'That track is locked: unlock it to edit its clips.'
    );
    const local = new OpError(locked, { op: 'removeClip', clipId: 'a' });
    expect(engineError(local, (id) => (id === 'v1' ? 'V1' : undefined))).toBe(
      'V1 is locked: unlock it to edit its clips.'
    );
  });

  it('says in words why a 360° view was refused', () => {
    const message =
      'Clip clp_9 needs a tagged equirectangular 360° video to use a spherical camera.';
    const said = engineError(api(400, 'unsupported_projection', message));
    expect(said).not.toContain('clp_9');
    expect(said).toContain('not marked as 360°');
  });

  it('says what an op the timeline refuses means', () => {
    const local = new OpError('clip clp_9 not found', { op: 'removeClip', clipId: 'clp_9' });
    expect(engineError(local)).not.toContain('clp_9');
    expect(engineError(local)).toContain('Nothing was changed');
  });

  it.each([
    [400, 'no_change', 'the proposed timeline is identical to fromVersion', 'already'],
    [404, 'not_found', 'project not found', 'This project no longer exists.'],
    [404, 'not_found', 'media not found', 'no longer in the project'],
    [409, 'revert_conflict', 'clip clp_1 changed since', 'later edit'],
    [409, 'needs_scarlet', 'This edit can’t be put back as it was.', 'Undo'],
    [500, 'internal_error', 'SQLITE_BUSY: database is locked', 'Try again'],
    [400, 'validation_error', 'request validation failed', 'Nothing was changed'],
  ])('puts %i %s in plain words', (status, code, message, said) => {
    expect(engineError(api(status, code, message))).toContain(said);
    expect(engineError(api(status, code, message))).not.toContain(message);
  });

  it('reads a failed request’s own error text', () => {
    expect(engineError('transcription provider "none" is not configured')).toBe(
      'Transcription is not set up. Add OpenTranscribe in Settings.'
    );
    expect(engineError(new Error('This edit can’t be put back as it was.'))).toContain('Undo');
  });
});
