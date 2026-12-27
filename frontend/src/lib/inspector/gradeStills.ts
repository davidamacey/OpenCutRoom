// Frames kept to grade the next clips by: each with the grade that drew it. They stay in this browser, per project.
import { Effect } from '@scarlet/timeline';

export interface Still {
  id: string;
  /** Timeline seconds. */
  time: number;
  /** The recording it shows. A tracked window follows that recording. */
  mediaId: string;
  /** The clip's `grade` effects. */
  grades: Effect[];
  /** Base64 JPEG. */
  jpeg: string;
}

export const MAX_STILLS = 12;

const key = (projectId: string) => `cutroom.grade.stills.${projectId}`;

/** A stored entry as a still, or null when it no longer reads as one (another version's grade, a damaged store). */
function asStill(entry: unknown): Still | null {
  const { id, time, mediaId, grades, jpeg } = (entry ?? {}) as Record<string, unknown>;
  if (typeof id !== 'string' || typeof time !== 'number' || typeof mediaId !== 'string')
    return null;
  // It goes into a `data:` address.
  if (typeof jpeg !== 'string' || !/^[A-Za-z0-9+/]+={0,2}$/.test(jpeg)) return null;
  const read = Effect.array().nonempty().safeParse(grades);
  if (!read.success || read.data.some((e) => e.type !== 'grade')) return null;
  return { id, time, mediaId, grades: read.data, jpeg };
}

export function readStills(projectId: string): Still[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(key(projectId)) ?? '[]');
    return Array.isArray(stored) ? stored.flatMap((entry) => asStill(entry) ?? []) : [];
  } catch {
    // Unreadable storage is an empty gallery; the next still writes it again.
    return [];
  }
}

function write(projectId: string, stills: Still[]): Still[] {
  localStorage.setItem(key(projectId), JSON.stringify(stills));
  return stills;
}

/** Keep `still` in front; the oldest goes past the limit. Throws when the browser's storage is full. */
export const addStill = (projectId: string, still: Still): Still[] =>
  write(projectId, [still, ...readStills(projectId)].slice(0, MAX_STILLS));

export const removeStill = (projectId: string, id: string): Still[] =>
  write(
    projectId,
    readStills(projectId).filter((s) => s.id !== id)
  );
