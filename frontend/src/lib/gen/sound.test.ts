import { describe, expect, it } from 'vitest';
import type { MusicReading } from '@scarlet/shared';
import { asset, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { buildSoundRequest, cutSpan, cutTempo, fitSeconds, musicIn, soundModels } from './sound.js';
import type { GenModel } from './types.js';

const limits = {
  min_seconds: 10,
  max_seconds: 60,
  max_count: 2,
  bpm: { min: 60, max: 180 },
  accepts: ['bpm' as const],
};

const model = (extra: Partial<GenModel> = {}) =>
  ({
    id: 'ace',
    kind: 'sound',
    capabilities: ['music'],
    available: true,
    limits,
    ...extra,
  }) as GenModel;

const cut = timeline([
  track('v1', 'video', [media('v', 0, 0, 40)]),
  track('a1', 'audio', [media('short', 0, 0, 2), media('song', 5, 8, 30, { speed: 2 })]),
]);
const files = [asset('m1', 100, 'audio')];

describe('the sound choices', () => {
  it('offers the models that can make the chosen sound', () => {
    const moss = model({ id: 'moss', capabilities: ['sound_effect'] });
    expect(soundModels([model(), moss], 'sound_effect').map((m) => m.id)).toEqual(['moss']);
  });

  it('spans the chosen clip, else the whole cut, else nothing', () => {
    expect(cutSpan(cut, 'song')).toEqual({ from: 5, to: 16, clip: true });
    expect(cutSpan(cut, null)).toEqual({ from: 0, to: 40, clip: false });
    expect(cutSpan(timeline([]), null)).toBeNull();
  });

  it('keeps a length inside what the model makes', () => {
    expect(fitSeconds(4, limits)).toBe(10);
    expect(fitSeconds(90, limits)).toBe(60);
    expect(fitSeconds(21.26, limits)).toBe(21.3);
  });

  it('takes the music that plays longest in the span', () => {
    expect(musicIn(cut, files, { from: 0, to: 40, clip: false }, null)?.id).toBe('song');
    expect(musicIn(cut, files, { from: 0, to: 3, clip: false }, null)?.id).toBe('short');
    expect(musicIn(cut, [asset('m1', 100, 'video')], cutSpan(cut, null)!, null)).toBeNull();
  });

  const heard = (tempo: MusicReading['tempo']) => ({ tempo }) as MusicReading;

  it('gives the tempo as the cut plays it, and none when it is unclear', () => {
    const song = musicIn(cut, files, cutSpan(cut, null)!, null)!;
    const steady = heard({ bpm: 60.2, confidence: 0.9, alternatives: [] });
    expect(cutTempo(song, steady, limits.bpm)).toEqual({ bpm: 120 });
    expect(cutTempo(song, heard({ unclear: 'speech' }), limits.bpm)).toEqual({
      why: 'The tempo of the music is unclear: speech',
    });
    const fast = heard({ bpm: 100, confidence: 0.9, alternatives: [] });
    expect(cutTempo(song, fast, limits.bpm)).toEqual({
      why: 'The music plays at 200 BPM, and this model takes 60 to 180.',
    });
  });

  const form = { sound: 'music' as const, prompt: ' calm ', seconds: 20, bpm: 120, count: 4 };

  it('sends only what the model takes', () => {
    expect(buildSoundRequest({ ...form, model: model(), branch: 'b' })).toEqual({
      params: {
        sound: 'music',
        prompt: 'calm',
        model: 'ace',
        seconds: 20,
        bpm: 120,
        count: 2,
        branch: 'b',
      },
    });
    const plain = model({ limits: { ...limits, accepts: [] } });
    expect(buildSoundRequest({ ...form, model: plain }).params.bpm).toBeUndefined();
    const effect = buildSoundRequest({ ...form, sound: 'sound_effect', model: model() });
    expect(effect.params.bpm).toBeUndefined();
  });
});
