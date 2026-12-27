// Which files the bin shows: the folder they are in.
import type { MediaAsset } from '@scarlet/timeline';

/** A file in `folder` or in one inside it. */
export const inFolder = (asset: MediaAsset, folder: string) =>
  asset.folder === folder || !!asset.folder?.startsWith(`${folder}/`);

/** The folders made by hand, those files are in, and their parents, once each. */
export function foldersOf(made: readonly string[], items: readonly MediaAsset[]): string[] {
  const all = new Set<string>();
  for (const path of [...made, ...items.map((m) => m.folder ?? '')]) {
    const parts = path ? path.split('/') : [];
    for (let i = 1; i <= parts.length; i++) all.add(parts.slice(0, i).join('/'));
  }
  return [...all].sort((a, b) => a.localeCompare(b));
}
