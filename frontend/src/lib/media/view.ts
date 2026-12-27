// Which files the bin shows, and in what order. Every filter narrows the others.
import type { MediaAsset } from '@scarlet/timeline';
import type { MediaFactsItem } from '#lib/api/generated/types.gen.js';

export type MediaSort = 'added' | 'name' | 'taken' | 'duration' | 'rating';

export interface MediaView {
  search: string;
  /** '' for every kind. */
  kind: '' | 'video' | 'audio' | 'image';
  /** `null` shows all media. */
  folder: string | null;
  /** 0 keeps the files without a rating. */
  minRating: number;
  /** '' for any. */
  keyword: string;
  sort: MediaSort;
}

export const ALL_MEDIA: MediaView = {
  search: '',
  kind: '',
  folder: null,
  minRating: 0,
  keyword: '',
  sort: 'added',
};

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

/** Everything a search looks through: the file's name and what is known of it. */
function words(asset: MediaAsset, facts: MediaFactsItem | undefined): string {
  const known = facts
    ? [
        facts.file_name,
        facts.caption,
        facts.place,
        facts.speech,
        ...facts.keywords,
        ...facts.objects,
        ...facts.people.map((p) => p.name),
      ]
    : [];
  return [asset.name, ...known].filter(Boolean).join('\n').toLowerCase();
}

export function viewMedia(
  items: readonly MediaAsset[],
  facts: ReadonlyMap<string, MediaFactsItem>,
  view: MediaView
): MediaAsset[] {
  const sought = view.search.trim().toLowerCase();
  const rating = (m: MediaAsset) => facts.get(m.id)?.rating ?? 0;
  const shown = items.filter(
    (m) =>
      (view.folder === null || inFolder(m, view.folder)) &&
      (!view.kind || m.kind === view.kind) &&
      rating(m) >= view.minRating &&
      (!view.keyword || !!facts.get(m.id)?.keywords.includes(view.keyword)) &&
      (!sought || words(m, facts.get(m.id)).includes(sought))
  );
  switch (view.sort) {
    case 'name':
      return shown.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
    case 'taken': {
      // Oldest first; a file without a time goes last.
      const taken = (m: MediaAsset) => facts.get(m.id)?.taken_local ?? '\uffff';
      return shown.sort((a, b) => (taken(a) < taken(b) ? -1 : taken(a) > taken(b) ? 1 : 0));
    }
    case 'duration':
      return shown.sort((a, b) => (b.duration ?? 0) - (a.duration ?? 0));
    case 'rating':
      return shown.sort((a, b) => rating(b) - rating(a));
    default:
      return shown;
  }
}
