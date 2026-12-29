// The 360° view of a clip as timeline ops. The angles between keys are the engine's own (`sphericalCameraAt`).
import {
  sphericalCameraAt,
  type KeyframeEase,
  type MediaAsset,
  type MediaClip,
  type SphericalCamera,
  type SphericalCameraPose,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { clamp, RANGES } from './numbers';
import { clipOps, keyAt, placed } from './ops';
import { mediaClip } from './targets';

export const is360 = (asset?: MediaAsset): boolean => asset?.projection === 'equirectangular';

/**
 * A 2:1 MP4 the engine has no projection for: one added before the engine read the tag is read again when a view is
 * saved, and one without the tag is refused.
 */
export const mayBe360 = (asset?: MediaAsset): boolean =>
  asset?.kind === 'video' &&
  !asset.projection &&
  !!asset.height &&
  asset.width === asset.height * 2 &&
  /\.mp4$/i.test(asset.path);

export type ViewKey = NonNullable<SphericalCamera['keyframes']>[number];

/** What a clip with no view yet starts from: ahead, level and as wide as a right angle. */
const AHEAD: SphericalCameraPose = { yaw: 0, pitch: 0, roll: 0, fov: RANGES.sphereFov.fallback };

export const viewKeys = (clip: MediaClip): ViewKey[] => clip.sphericalCamera?.keyframes ?? [];

/** The view `time` seconds into the clip. */
export const viewAt = (clip: MediaClip, time: number): SphericalCameraPose =>
  clip.sphericalCamera ? sphericalCameraAt(clip.sphericalCamera, time) : AHEAD;

const round = (value: number): number => Math.round(value * 1000) / 1000;

/** `from` with `change` on it, inside what the engine takes. */
function posed(
  from: SphericalCameraPose,
  change: Partial<SphericalCameraPose> = {}
): SphericalCameraPose {
  const to = { ...from, ...change };
  return {
    yaw: round(clamp(to.yaw, RANGES.sphereTurn)),
    pitch: round(clamp(to.pitch, RANGES.spherePitch)),
    roll: round(clamp(to.roll, RANGES.sphereTurn)),
    fov: round(clamp(to.fov, RANGES.sphereFov)),
  };
}

const cameraOps = (
  timeline: Timeline,
  clipId: string,
  change: (clip: MediaClip) => SphericalCamera | undefined
): TimelineOp[] => clipOps(timeline, clipId, (clip) => ({ sphericalCamera: change(clip) }));

/** `camera` moving by `keys`. With none left it stands still at `last`, the view of the key taken off. */
const withKeys = (
  camera: SphericalCamera,
  keys: ViewKey[],
  last: SphericalCameraPose
): SphericalCamera => (keys.length ? { ...camera, keyframes: keys } : posed(last));

/** Keep the view at `time` as a key, `change` applied to it. */
export const viewKeyOps = (
  timeline: Timeline,
  clipId: string,
  time: number,
  change: Partial<SphericalCameraPose> = {}
): TimelineOp[] =>
  cameraOps(timeline, clipId, (clip) => {
    const view = posed(viewAt(clip, time), change);
    const ease = keyAt(viewKeys(clip), time)?.ease ?? 'linear';
    return {
      ...(clip.sphericalCamera ?? view),
      keyframes: placed(viewKeys(clip), time, { ...view, time, ease }),
    };
  });

/** Change the view. One that moves by keys takes the change as a key at `time`, since its keys hide the still view. */
export function setViewOps(
  timeline: Timeline,
  clipId: string,
  change: Partial<SphericalCameraPose>,
  time: number
): TimelineOp[] {
  const clip = mediaClip(timeline, clipId)?.clip;
  if (clip && viewKeys(clip).length) return viewKeyOps(timeline, clipId, time, change);
  return cameraOps(timeline, clipId, (clip) => posed(viewAt(clip, 0), change));
}

export const removeViewKeyOps = (timeline: Timeline, clipId: string, time: number): TimelineOp[] =>
  cameraOps(timeline, clipId, (clip) => {
    const camera = clip.sphericalCamera;
    const key = keyAt(viewKeys(clip), time);
    return camera && key ? withKeys(camera, placed(viewKeys(clip), time), key) : camera;
  });

export const viewEaseOps = (
  timeline: Timeline,
  clipId: string,
  time: number,
  ease: KeyframeEase
): TimelineOp[] =>
  cameraOps(timeline, clipId, (clip) => {
    const camera = clip.sphericalCamera;
    const key = keyAt(viewKeys(clip), time);
    return camera && key
      ? { ...camera, keyframes: placed(viewKeys(clip), time, { ...key, ease }) }
      : camera;
  });

/** Take the key at `from` to `to`, where it replaces any key already there. */
export const moveViewKeyOps = (
  timeline: Timeline,
  clipId: string,
  from: number,
  to: number
): TimelineOp[] =>
  cameraOps(timeline, clipId, (clip) => {
    const camera = clip.sphericalCamera;
    const key = keyAt(viewKeys(clip), from);
    return camera && key
      ? { ...camera, keyframes: placed(placed(viewKeys(clip), from), to, { ...key, time: to }) }
      : camera;
  });

/** Take the view off: the clip shows the flat panorama again. */
export const removeViewOps = (timeline: Timeline, clipId: string): TimelineOp[] =>
  cameraOps(timeline, clipId, () => undefined);
