// cutroom's mask routes (crates/cutroom-server/src/wire/masks.rs), typed from the server's contract.
import type { FindMask, FollowMask, MaskFrame, MaskStatus } from '#lib/api/generated/types.gen.js';
import { apiGet, apiPost } from '#lib/api/http.js';
import { startJob } from '#lib/api/jobs.js';

/** The first picture can wait for the model to load. */
const FIND_TIMEOUT_MS = 90_000;

const under = (projectId: string) => `/projects/${encodeURIComponent(projectId)}/masks`;

export const maskStatus = () => apiGet<MaskStatus>('/masks');

export const findMask = (projectId: string, body: FindMask, signal: AbortSignal) =>
  apiPost<MaskFrame>(`${under(projectId)}/find`, body, { signal, timeoutMs: FIND_TIMEOUT_MS });

/** Answers with a job; its `result` is a `Followed`. */
export const followMask = (projectId: string, body: FollowMask) =>
  startJob(`${under(projectId)}/follow`, body);

/** What a finished follow answers (`docs/design/13_mask_contract.md`, "In our code"). */
export interface Followed {
  /** The mask video. */
  media_id: string;
  /** The change that waits for review. */
  change_id: string;
  /** The time of its first frame in the clip's file. */
  start_us: number;
  frames: number;
}

/** A job's result is untyped in the contract: null when it is not a follow's. */
export function followed(result: unknown): Followed | null {
  const it = result as Partial<Followed> | null | undefined;
  return typeof it?.media_id === 'string' && typeof it.start_us === 'number'
    ? (it as Followed)
    : null;
}
