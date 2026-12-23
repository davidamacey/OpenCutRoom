// Timeline markers as the engine's ops. A `chapter` marker becomes a chapter in an exported file.
import { Marker, newId, type TimelineOp } from '@scarlet/timeline';

export type MarkerKind = Marker['kind'];

/** The kinds a person sets; `agent` marks what the assistant left. */
export const MARKER_KINDS: readonly MarkerKind[] = Marker.shape.kind
  .removeDefault()
  .options.filter((kind) => kind !== 'agent');

export const addMarkerOps = (time: number, kind: MarkerKind, text: string): TimelineOp[] => [
  { op: 'addMarker', marker: Marker.parse({ id: newId('mk'), time, kind, text }) },
];

export const updateMarkerOps = (
  markerId: string,
  patch: Partial<Pick<Marker, 'kind' | 'text'>>
): TimelineOp[] => [{ op: 'updateMarker', markerId, patch }];

export const removeMarkerOps = (markerId: string): TimelineOp[] => [
  { op: 'removeMarker', markerId },
];
