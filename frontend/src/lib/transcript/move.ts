// Reordering the video from its transcript: a passage of the cut's words, with all that plays under it on every track,
// changes places with what lies between it and where it is dropped. Built from the engine's own steps and saved as one
// change, so one undo takes it back. The video keeps its length, so nothing outside the two stretches moves.
import {
  clipEnd,
  findClipLocation,
  isBlankCaption,
  newId,
  replayOnCopy,
  SLIVER,
  snapToFrame,
  splitClip,
  straightenCrossfades,
  type Clip,
  type Marker,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { lockedMessage } from '#lib/engine/errors.js';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';
import { updateOps } from '#lib/timeline/patch.js';
import type { HeardWord } from './heard.js';
import type { Paragraph } from './paragraphs.js';
import type { WordSpan } from './search.js';
import { quoteWords } from './wordRanges.js';

/** The steps of a move (none when it changes nothing), or why it can't be made. */
export type Move =
  | { ops: TimelineOp[]; description: string; problem?: undefined }
  | { ops?: undefined; description?: undefined; problem: string };

const SHARED =
  'These words can’t be moved: another clip speaks at the same time, and would be cut in two. Move the clips on the timeline.';
const SHARED_PLACE =
  'The words can’t go there: two clips speak at the same time. Choose a place before or after both.';

/** Where the speech before the word at `k` ends and the speech from it on starts: the two sides of that place. */
function sidesOf(timeline: Timeline, fps: number, words: readonly HeardWord[], k: number) {
  const [before, after] = [words[k - 1], words[k]];
  const locate = (word: HeardWord | undefined) =>
    word && findClipLocation(timeline, word.placements[0].clipId ?? '');
  const [left, right] = [locate(before), locate(after)];
  if (!left || !right) {
    return { end: left ? clipEnd(left.clip) : 0, start: right ? right.clip.timelineIn : 0 };
  }
  const [from, to] = [before.placements[0].end, after.placements[0].start];
  const end = clipEnd(left.clip);
  const start = right.clip.timelineIn;
  // Between two clips the footage nobody speaks over belongs to neither side.
  if (left.clip.id !== right.clip.id && end <= start + SLIVER) return { end, start };
  // In one clip, the middle of the pause; in a crossfade, its middle; else where the later clip comes in.
  const pause = snapToFrame((from + to) / 2, fps);
  const place =
    left.clip.id === right.clip.id
      ? pause
      : left.track.id === right.track.id
        ? (start + end) / 2
        : start;
  const inPause = Math.max(from, Math.min(place, Math.max(from, to)));
  return { end: inPause, start: inPause };
}

const crosses = (clip: Clip, at: number) =>
  clip.timelineIn + SLIVER < at && at < clipEnd(clip) - SLIVER;

/** The steps that divide `clip` at `at`. A caption stays whole on one side where the other would show no words of its own. */
function divide(clip: Clip, at: number): TimelineOp[] {
  const newClipId = newId('clip');
  const split: TimelineOp = { op: 'splitClip', clipId: clip.id, at, newClipId };
  if (clip.kind !== 'caption') return [split];
  const [left, right] = splitClip(clip, at, newClipId);
  const untimed = !clip.words?.length;
  const mostlyLeft = at - clip.timelineIn >= clipEnd(clip) - at;
  if (isBlankCaption(right) || (untimed && mostlyLeft)) return updateOps(clip, left);
  if (isBlankCaption(left) || untimed) return updateOps(clip, right);
  return [split];
}

/** Where a time goes when the stretches `lo` to `mid` and `mid` to `hi` change places. */
function swapped(time: number, lo: number, mid: number, hi: number): number {
  if (time < lo || time >= hi) return time;
  return time < mid ? time + hi - mid : time - (mid - lo);
}

function markerOps(markers: readonly Marker[], lo: number, mid: number, hi: number): TimelineOp[] {
  return markers.flatMap((marker): TimelineOp[] => {
    const time = swapped(marker.time, lo, mid, hi);
    if (time === marker.time) return [];
    if (marker.end === undefined) {
      return [{ op: 'updateMarker', markerId: marker.id, patch: { time } }];
    }
    // One over a stretch that comes apart stays where it is.
    const until = marker.time < mid ? mid : hi;
    if (marker.end > until) return [];
    const patch = { time, end: marker.end + time - marker.time };
    return [{ op: 'updateMarker', markerId: marker.id, patch }];
  });
}

/**
 * The clips that play on through a move instead of being cut by it: on an audio track, tied to no picture and saying
 * none of the cut’s words, and either on a track named for music or playing under both stretches.
 */
function beds(
  timeline: Timeline,
  words: readonly HeardWord[],
  lo: number,
  hi: number
): Set<string> {
  const speaking = new Set(words.flatMap((w) => w.placements.map((p) => p.clipId)));
  const under = (clip: Clip) => clip.timelineIn <= lo + SLIVER && clipEnd(clip) >= hi - SLIVER;
  const music = (track: Track) => /^music\b/i.test(track.name.trim());
  return new Set(
    timeline.tracks
      .filter((track) => track.kind === 'audio')
      .flatMap((track) =>
        track.clips.filter(
          (clip) => !clip.link && !speaking.has(clip.id) && (music(track) || under(clip))
        )
      )
      .map((clip) => clip.id)
  );
}

/** The steps that make the stretches `lo` to `mid` and `mid` to `hi` change places, on every track. */
function swapOps(
  timeline: Timeline,
  lo: number,
  mid: number,
  hi: number,
  still: ReadonlySet<string>
): TimelineOp[] {
  const ops: TimelineOp[] = [];
  let now = timeline;
  const add = (more: TimelineOp[]) => {
    if (!more.length) return;
    ops.push(...more);
    now = replayOnCopy(now, more);
  };
  const inside = (clip: Clip) => clip.timelineIn < hi - SLIVER && clipEnd(clip) > lo + SLIVER;
  const clips = () => now.tracks.flatMap((t) => t.clips).filter((c) => !still.has(c.id));

  // The engine moves a linked clip's partner with it, and would pair the pieces wrongly while they pass each other.
  const links = new Map<string, string>();
  for (const clip of clips()) if (clip.link && inside(clip)) links.set(clip.id, clip.link);
  add([...links.keys()].map((clipId) => ({ op: 'updateClip', clipId, patch: { link: null } })));

  const straight = structuredClone(now.tracks);
  for (const track of straight) for (const at of [lo, mid, hi]) straightenCrossfades(track, at, at);
  add(
    now.tracks.flatMap((t, i) =>
      t.clips.flatMap((c, j) => (still.has(c.id) ? [] : updateOps(c, straight[i].clips[j])))
    )
  );

  for (const at of [lo, mid, hi]) {
    for (const clip of clips().filter((c) => crosses(c, at))) {
      const steps = divide(clip, at);
      const link = links.get(clip.id);
      for (const step of steps) {
        if (link && step.op === 'splitClip' && step.newClipId) links.set(step.newClipId, link);
      }
      add(steps);
    }
  }

  for (const clip of clips()) {
    const middle = (clip.timelineIn + clipEnd(clip)) / 2;
    const by = swapped(middle, lo, mid, hi) - middle;
    if (!by) continue;
    ops.push({ op: 'moveClip', clipId: clip.id, timelineIn: Math.max(0, clip.timelineIn + by) });
  }
  for (const [clipId, link] of links) ops.push({ op: 'updateClip', clipId, patch: { link } });
  return [...ops, ...markerOps(timeline.markers, lo, mid, hi)];
}

/**
 * The steps that move the words of `span` to before the word at `before` (the count of words: to the end). `words` are
 * the cut's, as `timeline` plays them.
 */
export function moveSteps(
  timeline: Timeline,
  fps: number,
  words: readonly HeardWord[],
  span: WordSpan,
  before: number
): Move {
  const [from, to] = [Math.min(span.from, span.to), Math.max(span.from, span.to)];
  const chosen = words.slice(from, to + 1);
  const description = `Move ${quoteWords(chosen)}`;
  if (!chosen.length || (before >= from && before <= to + 1)) return { ops: [], description };
  if (chosen.some((w) => w.overlapTrack)) return { problem: SHARED };

  const { start } = sidesOf(timeline, fps, words, from);
  const { end } = sidesOf(timeline, fps, words, to + 1);
  const heardIn = (w: HeardWord) => {
    const middle = (w.placements[0].start + w.placements[0].end) / 2;
    return start < middle && middle < end;
  };
  if (words.filter(heardIn).length !== chosen.length) return { problem: SHARED };

  // Beside the words passed last, unless they are spoken over: then beside the ones on the other side of that place.
  const place = sidesOf(timeline, fps, words, before);
  const free = (word: HeardWord | undefined) => !!word && !word.overlapTrack;
  const sides = [
    { at: place.end, open: free(words[before - 1]) },
    { at: place.start, open: free(words[before]) },
  ];
  const side = (before > to ? sides : sides.reverse()).find((s) => s.open);
  if (!side) return { problem: SHARED_PLACE };

  const [lo, mid, hi] = before > to ? [start, end, side.at] : [side.at, start, end];
  if (mid - lo < SLIVER || hi - mid < SLIVER) return { ops: [], description };
  const still = beds(timeline, words, lo, hi);
  const locked = timeline.tracks.find(
    (t) =>
      t.locked &&
      t.clips.some(
        (c) => !still.has(c.id) && c.timelineIn < hi - SLIVER && clipEnd(c) > lo + SLIVER
      )
  );
  if (locked) return { problem: lockedMessage(locked.name) };
  return { ops: swapOps(timeline, lo, mid, hi, still), description };
}

/** The paragraphs `span` touches, and the place one paragraph further up (-1) or down (1); null at the end of the text. */
export function paragraphStep(
  read: readonly Paragraph[],
  span: WordSpan,
  step: -1 | 1
): { span: WordSpan; before: number } | null {
  const lastOf = (p: Paragraph) => p.words.at(-1)!.index;
  const holding = (index: number) => read.findIndex((p) => index <= lastOf(p));
  const first = holding(Math.min(span.from, span.to));
  const last = holding(Math.max(span.from, span.to));
  const passed = read[step < 0 ? first - 1 : last + 1];
  if (first < 0 || last < 0 || !passed) return null;
  return {
    span: { from: read[first].words[0].index, to: lastOf(read[last]) },
    before: step < 0 ? passed.words[0].index : lastOf(passed) + 1,
  };
}

/**
 * Queue the move of `span` to before the word at `before`, chosen on the `shown` timeline. Gives where the words are
 * now, or why they can't be moved; neither when nothing changes or the edit was refused (the controller says why).
 */
export function queueMove(
  controller: Pick<TimelineController, 'edit' | 'fps'>,
  words: readonly HeardWord[],
  shown: Timeline,
  span: WordSpan,
  before: number
): { now?: WordSpan; problem?: string } {
  const { ops, description, problem } = moveSteps(shown, controller.fps, words, span, before);
  if (!ops) return { problem };
  if (!ops.length || !controller.edit(ops, description)) return {};
  const more = Math.abs(span.to - span.from);
  const from = before > Math.max(span.from, span.to) ? before - more - 1 : before;
  return { now: { from, to: from + more } };
}
