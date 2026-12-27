// The words on screen broken into paragraphs for reading.
import type { HeardWord } from './heard.js';

export interface Paragraph {
  /** Playback time of the first word, when the video plays it. */
  start: number | undefined;
  speaker: string | undefined;
  mediaId: string;
  /** The track, where its speech overlaps another's. */
  trackId: string | undefined;
  words: HeardWord[];
}

const PAUSE_S = 2;
/** Two words said over each other step back less than this; footage moved to play earlier steps back more. */
const STEP_BACK_S = 0.5;
const SENTENCE_BREAK_AFTER = 40;
const LENGTH_MAX = 70;

const startOf = (w: HeardWord) => w.placements[0]?.start;

export function paragraphs(words: readonly HeardWord[]): Paragraph[] {
  const out: Paragraph[] = [];
  let previous: HeardWord | undefined;
  for (const word of words) {
    const current = out.at(-1);
    const speaker = word.word.speaker ?? word.word.audioSource;
    const pause = previous ? word.word.start - previous.word.end : 0;
    const full =
      !!current &&
      (current.words.length >= LENGTH_MAX ||
        (current.words.length >= SENTENCE_BREAK_AFTER &&
          /[.?!…]["”’)]?$/.test(previous!.word.text)));
    if (
      !current ||
      full ||
      pause >= PAUSE_S ||
      pause < -STEP_BACK_S ||
      current.speaker !== speaker ||
      current.mediaId !== word.mediaId ||
      current.trackId !== word.overlapTrack
    ) {
      out.push({
        start: startOf(word),
        speaker,
        mediaId: word.mediaId,
        trackId: word.overlapTrack,
        words: [word],
      });
    } else {
      current.words.push(word);
      current.start ??= startOf(word);
    }
    previous = word;
  }
  return out;
}
