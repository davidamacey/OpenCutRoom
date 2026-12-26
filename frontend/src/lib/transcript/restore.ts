// "Restore": put words cut out of the video back where they were cut, as steps the engine works out (`restoreCut`,
// `adjustCut`). A cut goes back whole and what was not chosen of it is taken out again, so every track cut there
// follows, which one clip put back by hand would not do.
import {
  applyOps,
  clipEnd,
  expandCutEdits,
  snapToFrame,
  timelineDuration,
  type MediaAsset,
  type MediaClip,
  type ProposedOp,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';
import { unmoved } from '#lib/timeline/unmoved.js';
import type { WordSpan } from './search.js';
import { mediaClipsFor, type MappedWord } from './transcriptMap.js';
import { quoteWords, type TimeRange } from './wordRanges.js';

export type Restored =
  | { steps: ProposedOp[]; description: string; problem?: undefined }
  | { steps?: undefined; description?: undefined; problem: string };

/** Most of the silence beside a chosen word that comes back with it, where the word next to it does not. */
const ROOM_S = 0.12;

const NOT_CUT = 'The video already plays these words.';
const NOT_HERE =
  'These words can’t be put back here: the video does not go on from them to the same recording. Place them from the source monitor.';
const BLOCKED =
  'These words can’t be put back: another clip lies across the cut, or one cut there with them has nothing more to play. Ask the assistant to put them back.';

/** A place the video leaves out some of a recording: between two of its clips, or before the first or after the last. */
interface Cut {
  kind: 'between' | 'start' | 'end';
  /** Where it is on the timeline. */
  at: number;
  /** The seconds of the recording left out. */
  from: number;
  to: number;
  speed: number;
}

/** The recording's cuts, in the order the video plays them. */
function cutsOf(timeline: Timeline, asset: MediaAsset, fps: number): Cut[] {
  const frame = 1 / fps;
  const duration = timelineDuration(timeline);
  const heard = new Set(mediaClipsFor(timeline, asset.id).map(({ clip }) => clip.id));
  const cuts: Cut[] = [];
  const straight = (clip: MediaClip | undefined): clip is MediaClip =>
    !!clip && heard.has(clip.id) && !clip.reverse && !clip.speedKeyframes?.length;
  for (const { clips } of timeline.tracks) {
    clips.forEach((item, i) => {
      const clip = item as MediaClip;
      const next = clips[i + 1] as MediaClip | undefined;
      if (!straight(clip)) return;
      const { speed, sourceIn, sourceOut } = clip;
      if (i === 0 && clip.timelineIn < frame / 2) {
        cuts.push({ kind: 'start', at: 0, from: 0, to: sourceIn, speed });
      }
      if (straight(next) && next.speed === speed && next.timelineIn - clipEnd(clip) < frame) {
        cuts.push({
          kind: 'between',
          at: next.timelineIn,
          from: sourceOut,
          to: next.sourceIn,
          speed,
        });
      }
      if (!next && duration - clipEnd(clip) < frame / 2) {
        const to = asset.duration ?? sourceOut;
        cuts.push({ kind: 'end', at: duration, from: sourceOut, to, speed });
      }
    });
  }
  return cuts.sort((a, b) => a.at - b.at);
}

const middle = ({ word }: MappedWord) => (word.start + word.end) / 2;

/** The stretches of the recording to put back at `cut`: the chosen words, runs of them together. */
function wantedAt(cut: Cut, inCut: readonly MappedWord[], isChosen: (w: MappedWord) => boolean) {
  const wanted: TimeRange[] = [];
  inCut.forEach((word, i) => {
    if (!isChosen(word)) return;
    const before = inCut[i - 1];
    const after = inCut[i + 1];
    const { start, end } = word.word;
    const room = (gap: number) => Math.min(ROOM_S, Math.max(0, gap) / 2);
    // Up to the clip beside the cut the footage runs on as it did; at the video's own start or end there is no clip.
    const from = before
      ? start - room(start - before.word.end)
      : cut.kind === 'start'
        ? Math.max(cut.from, start - ROOM_S)
        : cut.from;
    const to = after
      ? end + room(after.word.start - end)
      : cut.kind === 'end'
        ? Math.min(cut.to, end + ROOM_S)
        : cut.to;
    if (before && isChosen(before)) wanted.at(-1)!.end = to;
    else wanted.push({ start: from, end: to });
  });
  return wanted;
}

/**
 * The steps that put the cut words of `span` back on `timeline`, or why they can't be. `words` are the recording's, as
 * `timeline` plays them.
 */
export function restoreSteps(
  timeline: Timeline,
  media: readonly MediaAsset[],
  fps: number,
  words: readonly MappedWord[],
  span: WordSpan
): Restored {
  const [from, to] = [Math.min(span.from, span.to), Math.max(span.from, span.to)];
  const chosen = new Set(words.slice(from, to + 1));
  const missing = [...chosen].filter((w) => w.cut);
  const asset = media.find((m) => m.id === missing[0]?.mediaId);
  if (!asset) return { problem: NOT_CUT };

  const cuts = cutsOf(timeline, asset, fps);
  // Footage before the first clip or after the last can also be missing between two clips: there it was cut.
  const likely = [...cuts].sort(
    (a, b) => Number(b.kind === 'between') - Number(a.kind === 'between')
  );
  const cutOf = (w: MappedWord) => likely.find((c) => c.from <= middle(w) && middle(w) < c.to);
  const hit = new Set(missing.map(cutOf));
  if (hit.has(undefined)) return { problem: NOT_HERE };

  const steps: ProposedOp[] = [];
  // The latest first, so the times of the ones before it hold.
  for (const cut of cuts.filter((c) => hit.has(c)).reverse()) {
    const inCut = words.filter((w) => cut.from <= middle(w) && middle(w) < cut.to);
    const wanted = wantedAt(cut, inCut, (w) => chosen.has(w));
    const back = {
      start: cut.kind === 'start' ? wanted[0].start : cut.from,
      end: cut.kind === 'end' ? wanted.at(-1)!.end : cut.to,
    };
    const step: ProposedOp =
      cut.kind === 'between'
        ? { op: 'restoreCut', at: cut.at }
        : cut.kind === 'start'
          ? { op: 'adjustCut', at: cut.at, deltaEnd: (back.start - cut.to) / cut.speed }
          : { op: 'adjustCut', at: cut.at, deltaStart: (back.end - cut.from) / cut.speed };
    const unwanted = [
      ...wanted.map((w, i) => ({ start: i ? wanted[i - 1].end : back.start, end: w.start })),
      { start: wanted.at(-1)!.end, end: back.end },
    ];
    steps.push(step);
    for (const { start, end } of unwanted.reverse()) {
      const place = (source: number) =>
        snapToFrame(cut.at + (source - back.start) / cut.speed, fps);
      if (place(end) > place(start)) {
        steps.push({ op: 'rippleDelete', start: place(start), end: place(end) });
      }
    }
  }
  try {
    const ops = expandCutEdits(timeline, media, fps, steps).ops as TimelineOp[];
    const clips = mediaClipsFor(applyOps(timeline, ops), asset.id);
    const plays = (w: MappedWord) =>
      clips.some(({ clip }) => clip.sourceIn <= middle(w) && middle(w) < clip.sourceOut);
    // The tracks can have been cut by different lengths there, so what came back is checked, not assumed.
    if (!missing.every(plays)) return { problem: BLOCKED };
  } catch {
    return { problem: BLOCKED };
  }
  return { steps, description: `Restore ${quoteWords(missing)}` };
}

/**
 * Queue the restore of the words at `span` of `words`, chosen on the `shown` timeline: saved only if the video is still
 * laid out so when its turn comes. Returns why it cannot be made, or null once it is queued (the controller says it when
 * the save is refused).
 */
export function queueRestore(
  controller: Pick<TimelineController, 'propose' | 'fps'>,
  media: readonly MediaAsset[],
  words: readonly MappedWord[],
  shown: Timeline,
  span: WordSpan
): string | null {
  const { steps, description, problem } = restoreSteps(shown, media, controller.fps, words, span);
  if (!steps) return problem;
  void controller.propose(steps, description, unmoved(shown, steps));
  return null;
}
