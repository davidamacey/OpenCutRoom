import { describe, expect, it } from 'vitest';
import type { MediaAsset } from '@scarlet/timeline';
import { changesTimeline, mediaState, upsertMedia } from './state.js';

const asset = (extra: Partial<MediaAsset>): MediaAsset => ({
  id: 'a',
  kind: 'video',
  name: 'clip.mp4',
  path: 'clip.mp4',
  ...extra,
});

describe('mediaState', () => {
  it('reads a file with no status as ready', () => {
    expect(mediaState(asset({}))).toEqual({ kind: 'ready', label: 'Ready' });
    expect(mediaState(asset({ status: 'ready' })).kind).toBe('ready');
  });

  it('shows how far preparation is', () => {
    const state = mediaState(
      asset({ status: 'ingesting', preparation: { stage: 'waveform', fraction: 0.4 } })
    );
    expect(state).toEqual({ kind: 'processing', label: 'Reading the sound', fraction: 0.4 });
    expect(mediaState(asset({ status: 'ingesting' }))).toEqual({
      kind: 'processing',
      label: 'Importing',
    });
  });

  it("gives the engine's reason for a failure", () => {
    expect(mediaState(asset({ status: 'failed', error: 'No video stream.' }))).toEqual({
      kind: 'failed',
      label: 'No video stream.',
    });
  });

  it('names a missing original before anything else', () => {
    expect(mediaState(asset({ missing: true, status: 'ready' })).kind).toBe('failed');
  });
});

describe('upsertMedia', () => {
  it('replaces the same file in place and appends a new one', () => {
    const list = [asset({ id: 'a' }), asset({ id: 'b' })];
    expect(upsertMedia(list, asset({ id: 'a', name: 'new' })).map((m) => m.name)).toEqual([
      'new',
      'clip.mp4',
    ]);
    expect(upsertMedia(list, asset({ id: 'c' })).map((m) => m.id)).toEqual(['a', 'b', 'c']);
  });
});

describe('changesTimeline', () => {
  const ingesting = asset({ status: 'ingesting' });

  it('is false for preparation progress alone', () => {
    expect(
      changesTimeline(ingesting, { ...ingesting, preparation: { stage: 'preview', fraction: 0.4 } })
    ).toBe(false);
  });

  it('is true for a new file, a finished one, a new length or new words', () => {
    expect(changesTimeline(undefined, ingesting)).toBe(true);
    expect(changesTimeline(ingesting, { ...ingesting, status: 'ready' })).toBe(true);
    expect(changesTimeline(ingesting, { ...ingesting, duration: 3 })).toBe(true);
    expect(changesTimeline(ingesting, { ...ingesting, transcriptId: 't' })).toBe(true);
  });
});
