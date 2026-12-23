// Timeline markers as the engine's ops. A `chapter` marker becomes a chapter in an exported file.
import { Marker, newId, snapToFrame, type TimelineOp } from '@scarlet/timeline';

export type MarkerKind = Marker['kind'];

/** The kinds a person sets; `agent` marks what the assistant left. */
export const MARKER_KINDS: readonly MarkerKind[] = Marker.shape.kind
  .removeDefault()
  .options.filter((kind) => kind !== 'agent');

export const MARKER_LABELS: Record<MarkerKind, string> = {
  note: 'Note',
  chapter: 'Chapter',
  todo: 'To-do',
  agent: 'Assistant',
};

/** The marker on the frame at `time`, if any. */
export const markerAt = (markers: readonly Marker[], time: number, fps: number) =>
  markers.find((m) => snapToFrame(m.time, fps) === snapToFrame(time, fps));

/** The closest marker time on a later (`step` 1) or earlier (-1) frame than `time`. */
export function markerBeside(
  markers: readonly Marker[],
  time: number,
  fps: number,
  step: 1 | -1
): number | undefined {
  const here = snapToFrame(time, fps);
  const beyond = markers
    .map((m) => m.time)
    .filter((t) => (snapToFrame(t, fps) - here) * step > 0)
    .sort((a, b) => (a - b) * step);
  return beyond[0];
}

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
