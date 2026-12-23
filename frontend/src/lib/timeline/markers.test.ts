import { applyOps, Timeline } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { addMarkerOps, MARKER_KINDS, removeMarkerOps, updateMarkerOps } from './markers';
import { media, timeline, track } from './testFixtures';

const cut = Timeline.parse(timeline([track('v1', 'video', [media('a', 0, 0, 20)])]));

describe('markers', () => {
  it('offers the kinds a person sets, which leaves out the assistant’s', () => {
    expect(MARKER_KINDS).toEqual(['note', 'chapter', 'todo']);
  });

  it('adds, changes and removes a marker through the engine’s ops', () => {
    const added = applyOps(cut, addMarkerOps(4, 'chapter', 'Arrival'));
    expect(added.markers).toMatchObject([{ time: 4, kind: 'chapter', text: 'Arrival' }]);
    const { id } = added.markers[0]!;

    const renamed = applyOps(added, updateMarkerOps(id, { text: 'The beach' }));
    expect(renamed.markers[0]).toMatchObject({ kind: 'chapter', text: 'The beach', time: 4 });

    expect(applyOps(renamed, removeMarkerOps(id)).markers).toEqual([]);
  });
});
