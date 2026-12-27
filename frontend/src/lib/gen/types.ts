// The wire shapes of the generation routes, as `crates/cutroom-gen` serialises them, and of `GET /api/jobs` as
// `cutroom-core` does. `npm run gen:api` types replace these once the routes are in openapi.json.

import type { SoundLicence, SoundLimits, SoundParams } from '#lib/api/generated/types.gen.js';

export type ModelKind = 'image' | 'video' | 'sound';
export type Capability =
  't2v' | 'i2v' | 'last_frame' | 'image' | 'image_edit' | 'music' | 'sound_effect';

export interface GenModel {
  id: string;
  name: string;
  kind: ModelKind;
  capabilities: Capability[];
  available: boolean;
  state: string;
  reason: string | null;
  summary: string | null;
  best_for: string | null;
  sizes: string[];
  /** A sound model has none. */
  default_size: string | null;
  default_seconds: number | null;
  max_seconds: number | null;
  /** A sound model only. */
  limits?: SoundLimits | null;
  licence?: SoundLicence | null;
}

export interface ModelsResponse {
  available: boolean;
  /** A generation server is set up. */
  configured: boolean;
  reason: string | null;
  items: GenModel[];
  next_cursor: string | null;
  chat_model: string | null;
}

export interface Gap {
  track_id: string;
  start: number;
  end: number;
}

export interface GenParams {
  prompt: string;
  size?: string;
  model?: string;
  seconds?: number;
  from_frame?: { media_id?: string; version?: string; time: number };
  enhance?: boolean;
  clip_id?: string;
  gap?: Gap;
  /** The mix the clip, the gap and a frame of the cut belong to. */
  branch?: string;
}

export interface PictureRequest {
  video: boolean;
  params: GenParams;
}

/** `params.sound` tells it from a picture or video. */
export interface SoundJobRequest {
  params: SoundParams;
}

export type GenRequest = PictureRequest | SoundJobRequest;

export type JobState = 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled';

export interface Job {
  id: string;
  kind: string;
  project: string | null;
  state: JobState;
  progress: number;
  message: string | null;
  result: { media_id?: string; change_id?: string | null; prompt?: string } | null;
  error: string | null;
  created_at: number;
  updated_at: number;
}

export interface Take {
  id: string;
  project: string;
  clip: string | null;
  media_id: string;
  job: string | null;
  provider: string;
  model: string | null;
  prompt: string;
  used_at: number | null;
  created_at: number;
}

export interface TakeView extends Take {
  chosen: boolean;
}

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}
