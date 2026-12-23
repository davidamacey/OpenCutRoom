// What a selection asks the server to pull, the `/open?asset=&t=&end=` deep link, and the editor address it leads to.
import type { Item, PullRequest } from './types.js';

/** Seconds taken from a video when a deep link names a start but no end. */
const OPEN_SPAN = 10;
/** Seconds a photo stays among picked moments. */
const PHOTO_SPAN = 3;
const SAFE_ID = /^[A-Za-z0-9_-]{1,128}$/;

/**
 * The pull request for picked items. When any of them was found as a moment in a video, the spans go on the
 * timeline in the order picked; a whole video or a photo picked beside them goes there too. Without moments the
 * items are only copied.
 */
export function pullRequest(library: string, picks: Item[]): PullRequest {
  if (!picks.some((item) => item.moment)) {
    return { op_project: library, item_ids: picks.map((item) => item.image_id) };
  }
  const moments = picks.map((item) => ({
    image_id: item.image_id,
    start_s: item.moment?.start_s ?? 0,
    end_s: item.moment?.end_s ?? item.duration_s ?? PHOTO_SPAN,
  }));
  // A moment with no length would be refused by the server.
  return {
    op_project: library,
    item_ids: picks.map((item) => item.image_id),
    moments: moments.filter((m) => m.end_s > m.start_s),
  };
}

export interface OpenLink {
  asset: string;
  library: string | null;
  t: number | null;
  end: number | null;
}

function seconds(value: string | null): number | null {
  if (value === null || value.trim() === '') return null;
  const number = Number(value);
  return Number.isFinite(number) && number >= 0 ? number : null;
}

/** Null when the link names no usable item. A bad time is dropped, not guessed. */
export function parseOpenLink(params: Pick<URLSearchParams, 'get'>): OpenLink | null {
  const asset = params.get('asset') ?? '';
  if (!SAFE_ID.test(asset)) return null;
  const library = params.get('library');
  const t = seconds(params.get('t'));
  const end = seconds(params.get('end'));
  return {
    asset,
    library: library && SAFE_ID.test(library) ? library : null,
    t,
    end: end !== null && end > (t ?? 0) ? end : null,
  };
}

/** The pull for a new project made from a deep link. */
export function openPullRequest(library: string, link: OpenLink): PullRequest {
  if (link.t === null && link.end === null) {
    return { op_project: library, item_ids: [link.asset] };
  }
  const start = link.t ?? 0;
  return {
    op_project: library,
    moments: [{ image_id: link.asset, start_s: start, end_s: link.end ?? start + OPEN_SPAN }],
  };
}

/** The editor address for an item that is already in a project. */
export function projectAddress(project: string, media: string, link: OpenLink): string {
  const params = new URLSearchParams({ media });
  if (link.t !== null) params.set('t', String(link.t));
  if (link.end !== null) params.set('end', String(link.end));
  return `/p/${encodeURIComponent(project)}?${params}`;
}

export interface EditorLink {
  media: string;
  t: number;
  end: number | null;
}

/** What `projectAddress` put in the editor's address: the file to show, where, and the span to mark. */
export function parseEditorLink(params: Pick<URLSearchParams, 'get'>): EditorLink | null {
  const media = params.get('media') ?? '';
  if (!SAFE_ID.test(media)) return null;
  const t = seconds(params.get('t')) ?? 0;
  const end = seconds(params.get('end'));
  return { media, t, end: end !== null && end > t ? end : null };
}
