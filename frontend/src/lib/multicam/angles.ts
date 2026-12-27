// The angle viewer's reading of a timeline Scarlet's multicam sync built (packages/timeline/src/multicam.ts): `v1`
// plays one camera at a time and a hidden track `mc_1`, `mc_2`, ... holds each camera's synced footage. Dialogue cuts
// cut all of them alike, so what a camera shows at a time of the video is read from its own track.
import {
  applyOps,
  clipEnd,
  cutSliverLimit,
  snapToFrame,
  sourceAt,
  switchCameraOps,
  type MediaAsset,
  type MediaClip,
  type ProjectSettings,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';

export const MAX_ANGLES = 9;

const ANGLE_TRACK = /^mc_(\d+)$/;
/** Seconds within which two times are one. */
const MEET = 1e-3;

export interface Angle {
  mediaId: string;
  name: string;
  /** The camera's synced footage, in the order it plays. */
  clips: MediaClip[];
}

const mediaClips = (track: Track | undefined): MediaClip[] =>
  (track?.clips ?? [])
    .filter((c): c is MediaClip => c.kind === 'media' && c.enabled !== false)
    .sort((a, b) => a.timelineIn - b.timelineIn);

const clipAt = (clips: readonly MediaClip[], time: number): MediaClip | undefined =>
  clips.find((c) => c.timelineIn <= time + 1e-6 && clipEnd(c) > time + 1e-6);

/** The track the video shows, chosen as `switchCameraOps` chooses it. */
const programTrack = (timeline: Timeline): Track | undefined =>
  timeline.tracks.find((t) => t.kind === 'video' && !t.hidden) ??
  timeline.tracks.find((t) => t.kind === 'video');

export function readAngles(timeline: Timeline): Angle[] {
  return timeline.tracks
    .flatMap((track) => {
      const number = track.kind === 'video' ? ANGLE_TRACK.exec(track.id)?.[1] : undefined;
      const clips = number ? mediaClips(track) : [];
      const mediaId = clips[0]?.mediaId;
      if (!mediaId) return [];
      const name = track.name.replace(/^Angle \d+: /, '');
      return [{ number: Number(number), mediaId, name, clips }];
    })
    .sort((a, b) => a.number - b.number)
    .map(({ mediaId, name, clips }) => ({
      mediaId,
      name,
      clips: clips.filter((c) => c.mediaId === mediaId),
    }));
}

/** Where the camera's file stands at `time` of the video, and how fast it runs there; null where it has no picture. */
export function shotAt(angle: Angle, time: number): { time: number; speed: number } | null {
  const clip = clipAt(angle.clips, time);
  if (!clip) return null;
  // A held or reversed picture cannot be played forward: it is only ever moved to.
  const speed = clip.freezeFrame || clip.reverse ? 0 : (clip.speed ?? 1);
  return { time: sourceAt(clip, time), speed };
}

/** The camera on screen at `time`. */
export function onAir(timeline: Timeline, time: number): string | null {
  return clipAt(mediaClips(programTrack(timeline)), time)?.mediaId ?? null;
}

/**
 * The ops that show `angle` from `time` to the next cut of the video, as Final Cut's angle viewer does. On a cut it
 * takes the whole shot and adds no cut. Empty when the camera is on screen already.
 */
export function switchOps(
  timeline: Timeline,
  media: readonly MediaAsset[],
  settings: Pick<ProjectSettings, 'fps' | 'width' | 'height'>,
  angle: Angle,
  time: number
): TimelineOp[] {
  const { fps } = settings;
  const program = programTrack(timeline);
  if (!program) return [];
  const shots = mediaClips(program);

  // `switchCameraOps` moves an edge within half a frame of a cut onto it, so a cut between two frames is kept.
  let from = snapToFrame(time, fps);
  let current = clipAt(shots, from + MEET);
  // Just before a cut, a switch of those few frames would flash and leave the next shot as it was.
  if (current && clipEnd(current) - from <= cutSliverLimit(fps)) {
    from = clipEnd(current);
    current = clipAt(shots, from + MEET);
  }
  if (current?.mediaId === angle.mediaId) return [];

  const covering = clipAt(angle.clips, from + MEET);
  if (!covering) throw new Error(`${angle.name} has no picture at this point.`);
  const frame = 1 / fps;
  let covered = clipEnd(covering);
  for (const c of angle.clips) {
    if (c.timelineIn <= covered + frame) covered = Math.max(covered, clipEnd(c));
  }
  const end =
    (current && clipEnd(current)) ??
    shots.find((c) => c.timelineIn > from + MEET)?.timelineIn ??
    Infinity;
  const to = covered >= end - frame ? end : covered;

  const { ops, report } = switchCameraOps(
    timeline,
    media,
    fps,
    [{ from, to, mediaId: angle.mediaId }],
    { programTrackId: program.id, canvas: settings }
  );
  return [...ops, ...regrade(timeline, ops, report.colorLeftOff ?? [])];
}

/**
 * The grade a camera had on the video, put on the new shots of it: they are cut from its angle track, which does not
 * carry it. Scarlet names those shots and the grade, and leaves the putting back to its caller.
 */
function regrade(
  timeline: Timeline,
  ops: TimelineOp[],
  left: NonNullable<ReturnType<typeof switchCameraOps>['report']['colorLeftOff']>
): TimelineOp[] {
  if (!left.length) return [];
  const clips = applyOps(timeline, ops).tracks.flatMap((t) => t.clips);
  return left.flatMap(({ clipIds, effects }) => {
    const types = new Set(effects.map((e) => e.type));
    return clips
      .filter((c): c is MediaClip => c.kind === 'media' && clipIds.includes(c.id))
      .map((c): TimelineOp => ({
        op: 'updateClip',
        clipId: c.id,
        patch: { effects: [...c.effects.filter((e) => !types.has(e.type)), ...effects] },
      }));
  });
}
