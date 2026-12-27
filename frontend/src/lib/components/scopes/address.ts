// The address of one scope picture: cutroom draws it from the engine's still of that version and frame.
import { timelineDuration, type Timeline } from '@scarlet/timeline';

export const SCOPES = [
  { value: 'waveform', label: 'Waveform' },
  { value: 'parade', label: 'Parade' },
  { value: 'vectorscope', label: 'Vectorscope' },
  { value: 'histogram', label: 'Histogram' },
] as const;

export type ScopeKind = (typeof SCOPES)[number]['value'];

/**
 * The scope of the frame under `time`, kept within the cut's frames as the monitor's still is (`cutStillUrl`); `null`
 * for an empty cut. `attempt` makes a new address after a failure, so the picture is asked for again.
 */
export function scopesAddress(
  projectId: string,
  timeline: Timeline,
  fps: number,
  time: number,
  kind: ScopeKind,
  attempt: number
): string | null {
  const last = Math.ceil(timelineDuration(timeline) * fps - 1e-6) - 1;
  if (last < 0) return null;
  const frame = Math.max(0, Math.min(last, Math.floor(time * fps + 1e-7)));
  const query = new URLSearchParams({ version: timeline.version, t: String(frame / fps), kind });
  if (attempt) query.set('attempt', String(attempt));
  return `/api/projects/${encodeURIComponent(projectId)}/scopes?${query}`;
}
