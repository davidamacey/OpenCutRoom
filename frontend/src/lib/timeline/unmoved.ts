// An edit that names timeline times means what it did only while the video is laid out as it was when the edit was
// made: queued behind one the engine then refuses, the same times are another stretch of footage.
import { clipEnd, type Timeline, type TimelineOp } from '@scarlet/timeline';

/** Far under a frame: what the same edits computed twice may differ by. */
export const SAME_S = 0.001;

const TIME_FIELDS = ['timelineIn', 'timelineOut', 'sourceIn', 'sourceOut', 'time'];

/** Whether an op names only clips, tracks and markers. One not listed here, a new one too, is taken to name times. */
function namesNoTime(op: TimelineOp): boolean {
  switch (op.op) {
    case 'removeClip':
    case 'addTrack':
    case 'removeTrack':
    case 'updateTrack':
    case 'removeMarker':
    case 'setTimeline':
      return true;
    case 'updateClip':
    case 'updateMarker':
      return !TIME_FIELDS.some((field) => field in op.patch);
    default:
      return false;
  }
}

/**
 * What lies where: each track's clips by their times, footage and whether they are linked. Not by id, since the engine
 * names the far half of a clip it cuts through by its own.
 */
function layout(timeline: Timeline): (string | number | boolean)[] {
  return timeline.tracks.flatMap((track) => [
    track.id,
    !!track.locked,
    ...track.clips.flatMap((clip) => [
      clip.timelineIn,
      clipEnd(clip),
      clip.kind === 'media' ? clip.mediaId : clip.kind === 'caption' ? clip.text : clip.kind,
      clip.kind === 'media' ? clip.sourceIn : 0,
      !!clip.link,
    ]),
  ]);
}

function sameLayout(a: Timeline, b: Timeline): boolean {
  const [was, is] = [layout(a), layout(b)];
  return (
    was.length === is.length &&
    was.every((value, i) => {
      const now = is[i];
      return typeof value === 'number' && typeof now === 'number'
        ? Math.abs(value - now) < SAME_S
        : value === now;
    })
  );
}

/**
 * The check an edit made on `shown` carries to its turn in the queue (the controller's `holds`): for ops that name
 * times, that the video is still laid out so. None for ops that name only clips.
 */
export function unmoved(
  shown: Timeline | null,
  ops: readonly TimelineOp[]
): ((timeline: Timeline) => boolean) | undefined {
  if (!shown || ops.every(namesNoTime)) return undefined;
  return (timeline) => sameLayout(shown, timeline);
}

/** The message for an edit that was not made because the video is not the one it was aimed at. */
export const changedUnder = (description: string) =>
  `${description}: not saved. The video changed under it; choose again.`;
