import type { MediaAsset } from '@scarlet/timeline';

export type MediaState =
  | { kind: 'ready' | 'failed'; label: string }
  | { kind: 'processing'; label: string; fraction?: number };

const STAGE = {
  preview: 'Making the preview',
  waveform: 'Reading the sound',
  fingerprint: 'Checking the file',
} as const;

/** What the bin says about a file. A file with no status is ready. */
export function mediaState(asset: MediaAsset): MediaState {
  if (asset.missing) return { kind: 'failed', label: 'The original file is missing' };
  if (asset.status === 'failed')
    return { kind: 'failed', label: asset.error ?? 'Could not be read' };
  if (asset.status !== 'ingesting') return { kind: 'ready', label: 'Ready' };
  const preparation = asset.preparation;
  return preparation
    ? { kind: 'processing', label: STAGE[preparation.stage], fraction: preparation.fraction }
    : { kind: 'processing', label: 'Importing' };
}

export function upsertMedia(list: readonly MediaAsset[], asset: MediaAsset): MediaAsset[] {
  return list.some((m) => m.id === asset.id)
    ? list.map((m) => (m.id === asset.id ? asset : m))
    : [...list, asset];
}
