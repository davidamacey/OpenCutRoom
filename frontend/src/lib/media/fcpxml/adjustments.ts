// Final Cut's XML cannot say an adjustment clip, so our exports leave it out. Coming back, the ones of the current cut
// are laid over the same pictures again.
import {
  clipEnd,
  makeTimeMap,
  newId,
  type AdjustmentClip,
  type Timeline,
  type Track,
} from '@scarlet/timeline';

/** `tracks` with the adjustment clips of `base` over what is left of the pictures each one covered. */
export function withAdjustments(base: Timeline, tracks: Track[], fps: number): Track[] {
  const video = base.tracks.filter((t) => t.kind === 'video');
  if (!video.some((t) => t.clips.some((c) => c.kind === 'adjustment'))) return tracks;
  const map = makeTimeMap(base, { ...base, tracks }, fps);
  const cuts = video.flatMap((t) =>
    t.clips.flatMap((c) => (c.kind === 'adjustment' ? [] : [c.timelineIn, clipEnd(c)]))
  );

  const moved = (clip: AdjustmentClip): AdjustmentClip[] => {
    const { timelineIn, timelineOut } = clip;
    const inside = cuts.filter((t) => t > timelineIn && t < timelineOut);
    const starts = [timelineIn, ...inside].map((t) => map(t, 'right'));
    const ends = [...inside, timelineOut].map((t) => map(t, 'left'));
    const left = (times: (number | null)[]) => times.filter((t): t is number => t !== null);
    const start = Math.min(...left(starts));
    const end = Math.max(...left(ends));
    return end - start >= 0.5 / fps ? [{ ...clip, timelineIn: start, timelineOut: end }] : [];
  };

  const next = [...tracks];
  video.forEach((was, i) => {
    const looks = was.clips.flatMap((c) => (c.kind === 'adjustment' ? moved(c) : []));
    if (!looks.length) return;
    const at = next.findIndex((t) => t.id === was.id);
    const free =
      at >= 0 &&
      looks.every((look) =>
        next[at]!.clips.every(
          (c) => clipEnd(c) <= look.timelineIn + 1e-6 || c.timelineIn >= look.timelineOut - 1e-6
        )
      );
    if (free) {
      const clips = [...next[at]!.clips, ...looks].sort((a, b) => a.timelineIn - b.timelineIn);
      next[at] = { ...next[at]!, clips };
      return;
    }
    const below = new Set(video.slice(0, i + 1).map((t) => t.id));
    const under = next.findLastIndex((t) => t.kind === 'video' && below.has(t.id));
    const id = at < 0 ? was.id : newId('trk');
    next.splice(Math.max(1, under + 1), 0, { ...was, id, clips: looks });
  });
  return next;
}
