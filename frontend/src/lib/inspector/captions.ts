// Caption text and style. A clip's style lies over its track's, which lies over the whole video's.
import {
  CaptionStyle,
  findClipLocation,
  type CaptionClip,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { updateOps } from '#lib/timeline/patch.js';

export type StyleScope = 'video' | 'track' | 'caption';
export type StyleChange = Partial<CaptionStyle>;

export interface CaptionTarget {
  track: Track | null;
  clip: CaptionClip | null;
}

/** The selected caption and its track; with none selected, the first caption track. */
export function captionTarget(timeline: Timeline, ids: readonly string[]): CaptionTarget {
  for (const id of ids) {
    const found = findClipLocation(timeline, id);
    if (found?.clip.kind === 'caption') return { track: found.track, clip: found.clip };
  }
  return { track: timeline.tracks.find((t) => t.kind === 'caption') ?? null, clip: null };
}

/** The style a scope shows: its own settings over those above it, over Scarlet's defaults. */
export function styleAt(
  timeline: Timeline,
  target: CaptionTarget,
  scope: StyleScope
): CaptionStyle {
  return CaptionStyle.parse({
    ...timeline.captionStyle,
    ...(scope !== 'video' && target.track?.captionStyle),
    ...(scope === 'caption' && target.clip?.style),
  });
}

export function styleOps(
  target: CaptionTarget,
  scope: StyleScope,
  change: StyleChange
): TimelineOp[] {
  // The engine merges a video's or a track's style with what it has; a clip's is replaced whole.
  if (scope === 'video') return [{ op: 'setTimeline', patch: { captionStyle: change } }];
  if (scope === 'track') {
    if (!target.track) return [];
    return [{ op: 'updateTrack', trackId: target.track.id, patch: { captionStyle: change } }];
  }
  const { clip } = target;
  return clip ? updateOps(clip, { ...clip, style: { ...clip.style, ...change } }) : [];
}

/** New words for a caption. The old word timings no longer fit them. */
export function captionTextOps(timeline: Timeline, clipId: string, text: string): TimelineOp[] {
  const found = findClipLocation(timeline, clipId);
  if (found?.clip.kind !== 'caption' || !text.trim() || text === found.clip.text) return [];
  const patch: Record<string, unknown> = { text };
  if (found.clip.words) patch.words = [];
  return [{ op: 'updateClip', clipId, patch }];
}

/** `#RRGGBB` and an opacity as the colour the engine keeps, the opacity last. */
export function withAlpha(rgb: string, opacity: number): string {
  if (opacity >= 1) return rgb.toUpperCase();
  const alpha = Math.round(Math.max(0, opacity) * 255)
    .toString(16)
    .padStart(2, '0');
  return `${rgb}${alpha}`.toUpperCase();
}

/** A stored colour as a colour input's `#rrggbb` and an opacity; `fallback` when it is a colour name or unset. */
export function splitColor(
  color: string | undefined,
  fallback: string
): { rgb: string; opacity: number } {
  const hex = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(color ?? '');
  if (!hex) return { rgb: fallback, opacity: color ? 1 : 0 };
  return {
    rgb: `#${hex[1]!.toLowerCase()}`,
    opacity: hex[2] ? parseInt(hex[2], 16) / 255 : 1,
  };
}
