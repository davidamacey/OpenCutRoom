// The two frames that matter while an edit is trimmed (ripple, roll, slip, slide), read off the timeline as it will be
// once the drag is let go. Source frames: no effects, transform or layers above.
import {
  clipEnd,
  findClipLocation,
  linkedPartners,
  playsInto,
  sourceAt,
  type Clip,
  type Timeline,
  type Track,
} from '@scarlet/timeline';
import type { Gesture } from './drag';

export type Picture =
  { kind: 'media'; mediaId: string; time: number } | { kind: 'color'; color: string };

export interface TrimSide {
  label: string;
  /** Null where no clip meets that edge: the screen is black there. */
  picture: Picture | null;
}

export interface TrimFrames {
  sides: [TrimSide, TrimSide];
}

interface Spot {
  clip: Clip;
  track: Track;
}

/** The dragged clip's picture: itself on a video track, or the one its sound is linked to. */
function pictured(tl: Timeline, clipId: string): Spot | null {
  const found = findClipLocation(tl, clipId);
  if (!found) return null;
  if (found.track.kind === 'video') return found;
  return linkedPartners(tl, found.clip).find((p) => p.track.kind === 'video') ?? null;
}

const before = ({ clip, track }: Spot) =>
  track.clips.find((c) => c !== clip && playsInto(c, clip)) ?? null;
const after = ({ clip, track }: Spot) =>
  track.clips.find((c) => c !== clip && playsInto(clip, c)) ?? null;

function frame(clip: Clip | null | undefined, time: number): Picture | null {
  if (clip?.kind === 'color') return { kind: 'color', color: clip.color };
  if (clip?.kind !== 'media') return null;
  // To the millisecond, so a pointer resting on one frame asks for one address.
  const at = Math.round(sourceAt(clip, time) * 1000) / 1000;
  return { kind: 'media', mediaId: clip.mediaId, time: Math.max(0, at) };
}

/**
 * The frames for `gesture`, or null when it is not a trim the view follows. Which clips are compared is read on `base`,
 * where they still meet; their frames on `shown`, the drag's preview.
 */
export function trimFrames(
  base: Timeline,
  shown: Timeline,
  gesture: Gesture,
  fps: number
): TrimFrames | null {
  const { tool, zone, clipId } = gesture;
  const onEdge = tool === 'ripple' || tool === 'roll';
  if (!onEdge && tool !== 'slip' && tool !== 'slide') return null;
  if (onEdge === (zone === 'body')) return null;
  const spot = pictured(base, clipId);
  if (!spot || spot.clip.kind === 'adjustment') return null;

  const now = (clip: Clip | null) => (clip ? findClipLocation(shown, clip.id)?.clip : null);
  const first = (clip: Clip | null, label: string): TrimSide => {
    const c = now(clip);
    return { label, picture: c ? frame(c, c.timelineIn) : null };
  };
  const last = (clip: Clip | null, label: string): TrimSide => {
    const c = now(clip);
    return { label, picture: c ? frame(c, clipEnd(c) - 1 / fps) : null };
  };

  if (tool === 'slip') {
    return { sides: [first(spot.clip, 'First frame'), last(spot.clip, 'Last frame')] };
  }
  let out: Clip | null;
  let into: Clip | null;
  if (tool === 'slide') [out, into] = [before(spot), after(spot)];
  else if (zone === 'head') [out, into] = [before(spot), spot.clip];
  else [out, into] = [spot.clip, after(spot)];
  if (tool === 'roll' && !(out && into)) return null;
  return { sides: [last(out, 'Last frame out'), first(into, 'First frame in')] };
}
