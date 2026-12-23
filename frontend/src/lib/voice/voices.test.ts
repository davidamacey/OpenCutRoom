import { describe, expect, it } from 'vitest';
import type { Timeline } from '@scarlet/timeline';
import type { Voice } from '#lib/api/voice.js';
import { byModel, clock, previewText, selectedMediaClip, voiceLabel } from './voices.js';

const voice = (model: string, id: string, extra: Partial<Voice> = {}): Voice => ({
  model,
  model_name: model.toUpperCase(),
  id,
  name: id,
  language: null,
  saved: false,
  max_chars: 4096,
  ...extra,
});

describe('voice helpers', () => {
  it('groups voices by model and marks saved ones', () => {
    const groups = byModel([voice('a', '1'), voice('b', '2'), voice('a', '3')]);
    expect(groups.map((g) => [g.name, g.voices.length])).toEqual([
      ['A', 2],
      ['B', 1],
    ]);
    expect(voiceLabel(voice('a', 'Gran', { saved: true, language: 'en' }))).toBe(
      'Gran (saved, en)'
    );
    expect(voiceLabel(voice('a', 'Heart'))).toBe('Heart');
  });

  it('cuts a preview by characters, not by UTF-16 units', () => {
    expect(Array.from(previewText(`  ${'\u{1F600}'.repeat(300)}`))).toHaveLength(200);
  });

  it('works only on one selected media clip', () => {
    const timeline = {
      tracks: [
        {
          clips: [
            { id: 'm', kind: 'media' },
            { id: 't', kind: 'title' },
          ],
        },
      ],
    } as unknown as Timeline;
    expect(selectedMediaClip(timeline, ['m'])).toBe('m');
    expect(selectedMediaClip(timeline, ['t'])).toBeNull();
    expect(selectedMediaClip(timeline, ['m', 't'])).toBeNull();
    expect(selectedMediaClip(null, ['m'])).toBeNull();
  });

  it('writes times as minutes and seconds', () => {
    expect([clock(0), clock(59.96), clock(75.25)]).toEqual(['0:00.0', '1:00.0', '1:15.3']);
  });
});
