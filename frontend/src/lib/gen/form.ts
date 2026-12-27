// The choices of the generate form, worked out from the models and the timeline.
import { clipEnd, type Timeline } from '@scarlet/timeline';
import type { Gap, GenModel, ModelKind, PictureRequest } from './types.js';

/** Shorter stretches between clips are cut joins, not gaps to fill. */
const MIN_GAP_SECONDS = 0.5;
/** The provenance name generated files are imported with. */
export const GENERATED_BY = 'OpenCutRoom generate';

export function modelsOfKind(models: GenModel[], kind: ModelKind): GenModel[] {
  return models.filter((m) => m.kind === kind);
}

/** The chosen model while it can still be used, else the first that can. */
export function pickModel(models: GenModel[], wanted: string): GenModel | null {
  const usable = models.filter((m) => m.available);
  return usable.find((m) => m.id === wanted) ?? usable[0] ?? null;
}

const shape = (size: string) => {
  const [w, h] = size.split('x').map(Number);
  return Math.sign(w - h);
};

/** The chosen size if the model offers it, else one shaped like the project's picture. */
export function pickSize(model: GenModel, wanted: string, width: number, height: number): string {
  if (model.sizes.includes(wanted)) return wanted;
  const want = Math.sign(width - height);
  const usual = model.default_size ?? '';
  if (shape(usual) === want) return usual;
  return model.sizes.find((s) => shape(s) === want) ?? usual;
}

/** The empty stretches on video tracks, between clips or before the first. */
export function findGaps(timeline: Timeline | null): Gap[] {
  const gaps: Gap[] = [];
  for (const track of timeline?.tracks ?? []) {
    if (track.kind !== 'video') continue;
    let end = 0;
    for (const clip of [...track.clips].sort((a, b) => a.timelineIn - b.timelineIn)) {
      if (clip.timelineIn - end >= MIN_GAP_SECONDS)
        gaps.push({ track_id: track.id, start: end, end: clip.timelineIn });
      end = Math.max(end, clipEnd(clip));
    }
  }
  return gaps.sort((a, b) => a.start - b.start);
}

export const gapKey = (gap: Gap) => `${gap.track_id}:${gap.start}:${gap.end}`;

/** The frame number showing at `time`. */
export const frameAt = (time: number, fps: number) => Math.max(0, Math.floor(time * fps + 1e-6));

export type Target =
  { type: 'file' } | { type: 'take'; clipId: string } | { type: 'gap'; gap: Gap };

export interface GenForm {
  video: boolean;
  prompt: string;
  model: GenModel;
  size: string;
  seconds: number;
  /** Timeline time of the first frame, or null to start from words alone. */
  frameTime: number | null;
  version: string;
  enhance: boolean;
  /** The mix on screen. */
  branch?: string;
  target: Target;
}

export function buildRequest(form: GenForm): PictureRequest {
  const { video, target } = form;
  const request: PictureRequest = {
    video,
    params: {
      prompt: form.prompt.trim(),
      model: form.model.id,
      size: form.size,
      enhance: form.enhance,
      branch: form.branch,
    },
  };
  if (video) {
    const longest = form.model.max_seconds ?? form.seconds;
    request.params.seconds = Math.min(
      target.type === 'gap' ? target.gap.end - target.gap.start : form.seconds,
      longest
    );
    // For a gap the server starts from the frame before it.
    if (form.frameTime !== null && target.type !== 'gap' && form.model.capabilities.includes('i2v'))
      request.params.from_frame = { version: form.version, time: form.frameTime };
  }
  if (target.type === 'take') request.params.clip_id = target.clipId;
  if (target.type === 'gap') request.params.gap = target.gap;
  return request;
}
