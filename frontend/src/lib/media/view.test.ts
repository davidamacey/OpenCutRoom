import { describe, expect, it } from 'vitest';
import type { MediaAsset } from '@scarlet/timeline';
import type { MediaFactsItem } from '#lib/api/generated/types.gen.js';
import { ALL_MEDIA, foldersOf, viewMedia, type MediaView } from './view.js';

const asset = (id: string, extra: Partial<MediaAsset> = {}) =>
  ({ id, name: `${id}.mp4`, kind: 'video', path: id, ...extra }) as MediaAsset;

const fact = (id: string, extra: Partial<MediaFactsItem> = {}): [string, MediaFactsItem] => [
  id,
  {
    media_id: id,
    name: `${id}.mp4`,
    kind: 'video',
    rating: 0,
    keywords: [],
    people: [],
    objects: [],
    favourite: false,
    analysis: { source: 'none' },
    ...extra,
  },
];

const items = [
  asset('beach', { folder: 'Trip/Day 1', duration: 30 }),
  asset('boat', { folder: 'Trip', duration: 5 }),
  asset('song', { kind: 'audio', duration: 200 }),
];
const facts = new Map([
  fact('beach', { rating: 5, keywords: ['Sand'], taken_local: '2026-06-02T10:00:00' }),
  fact('boat', {
    rating: 2,
    keywords: ['sea'],
    caption: 'A red boat',
    taken_local: '2026-06-01T09:00:00',
  }),
]);

const ids = (view: Partial<MediaView>) =>
  viewMedia(items, facts, { ...ALL_MEDIA, ...view }).map((m) => m.id);

describe('viewMedia', () => {
  it('keeps the order the files were added in', () => {
    expect(ids({})).toEqual(['beach', 'boat', 'song']);
  });

  it('searches the name and what is known, without regard to case', () => {
    expect(ids({ search: 'RED boat' })).toEqual(['boat']);
    expect(ids({ search: 'sand' })).toEqual(['beach']);
    expect(ids({ search: 'song' })).toEqual(['song']);
  });

  it('combines filters: each one narrows the others', () => {
    expect(ids({ folder: 'Trip' })).toEqual(['beach', 'boat']);
    expect(ids({ folder: 'Trip', minRating: 3 })).toEqual(['beach']);
    expect(ids({ folder: 'Trip', minRating: 3, search: 'boat' })).toEqual([]);
    expect(ids({ kind: 'audio', minRating: 1 })).toEqual([]);
    expect(ids({ keyword: 'sea', folder: 'Trip' })).toEqual(['boat']);
  });

  it('does not take a folder for another whose name starts the same', () => {
    const other = [asset('a', { folder: 'Trips' })];
    expect(viewMedia(other, new Map(), { ...ALL_MEDIA, folder: 'Trip' })).toEqual([]);
  });

  it('sorts, with files that lack the value last', () => {
    expect(ids({ sort: 'name' })).toEqual(['beach', 'boat', 'song']);
    expect(ids({ sort: 'taken' })).toEqual(['boat', 'beach', 'song']);
    expect(ids({ sort: 'duration' })).toEqual(['song', 'beach', 'boat']);
    expect(ids({ sort: 'rating' })).toEqual(['beach', 'boat', 'song']);
  });
});

describe('foldersOf', () => {
  it('names the made folders, those of files, and their parents, once each', () => {
    expect(foldersOf(['Empty'], items)).toEqual(['Empty', 'Trip', 'Trip/Day 1']);
  });
});
