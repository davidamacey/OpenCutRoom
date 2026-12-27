import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { MusicReading } from '@scarlet/shared';
import { beatsOn, toggleBeats } from './beats';
import type { TimelineController } from './controller.svelte';
import { asset, media, timeline, track } from './testFixtures';
import { toast } from '#lib/stores/toast.svelte.js';

vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

const reading = (beats: number[], downbeats: number[] = []) =>
  ({
    mediaId: 'm1',
    beats,
    downbeats,
    tempo: { bpm: 120, confidence: 0.8, alternatives: [] },
  }) as unknown as MusicReading & { mediaId: string };

const beat = (time: number, bar_position: number | null) => ({
  time,
  bar_position,
  source: 'music-beats',
  confidence: 0.8,
});

describe('beatsOn', () => {
  it('maps beats through a trimmed, sped-up clip and drops those outside its trim', () => {
    const tl = timeline([track('a1', 'audio', [media('s', 4, 10, 16, { speed: 2 })])]);
    expect(beatsOn(tl, reading([9, 10, 12, 14, 17], [12]))).toEqual([
      beat(4, null),
      beat(5, 1),
      beat(6, 2),
    ]);
  });

  it('shows no grid when the tempo is unclear', () => {
    const tl = timeline([track('a1', 'audio', [media('s', 0, 0, 4)])]);
    const unclear = { ...reading([1, 2]), tempo: { unclear: 'no steady pulse' } };
    expect(beatsOn(tl, unclear)).toEqual([]);
  });

  it('reads only sound tracks, and not the clips left out', () => {
    const tl = timeline([
      track('v1', 'video', [media('v', 0, 0, 4)]),
      track('a1', 'audio', [media('s', 10, 0, 4), media('t', 20, 0, 4)]),
    ]);
    expect(beatsOn(tl, reading([1]), ['t']).map((b) => b.time)).toEqual([11]);
  });

  it('has nothing without a reading', () => {
    expect(beatsOn(timeline([]), null)).toEqual([]);
  });
});

describe('toggleBeats', () => {
  const controller = () =>
    ({
      beatReading: null,
      beatsLoading: false,
      session: { projectId: 'p1', project: { media: [asset('m1', 100, 'audio')] } },
    }) as unknown as TimelineController;

  beforeEach(() => vi.clearAllMocks());

  it('reads the file once, then hides its beats', async () => {
    const at = controller();
    const engine = { musicBeats: vi.fn().mockResolvedValue({ beats: [1], tempo: { bpm: 120 } }) };
    await toggleBeats(at, engine, 'm1');
    expect(engine.musicBeats).toHaveBeenCalledWith('p1', 'm1', {});
    expect(at.beatReading?.mediaId).toBe('m1');
    await toggleBeats(at, engine, 'm1');
    expect(at.beatReading).toBeNull();
    expect(engine.musicBeats).toHaveBeenCalledTimes(1);
  });

  it('says why when the engine refuses', async () => {
    const at = controller();
    const engine = { musicBeats: vi.fn().mockRejectedValue(new Error('no sound')) };
    await toggleBeats(at, engine, 'm1');
    expect(toast.error).toHaveBeenCalled();
    expect(at.beatsLoading).toBe(false);
  });
});
