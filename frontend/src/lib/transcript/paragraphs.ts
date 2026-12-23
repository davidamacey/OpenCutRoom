// The words on screen broken into paragraphs for reading.
import type { MappedWord } from './transcriptMap.js';

export interface Paragraph {
  /** Playback time of the first word, when the video plays it. */
  start: number | undefined;
  speaker: string | undefined;
  mediaId: string;
  words: MappedWord[];
}

const PAUSE_S = 2;
const SENTENCE_BREAK_AFTER = 40;
const LENGTH_MAX = 70;

const startOf = (w: MappedWord) => w.placements[0]?.start;

export function paragraphs(words: readonly MappedWord[]): Paragraph[] {
  const out: Paragraph[] = [];
  let previous: MappedWord | undefined;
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
      current.speaker !== speaker ||
      current.mediaId !== word.mediaId
    ) {
      out.push({ start: startOf(word), speaker, mediaId: word.mediaId, words: [word] });
    } else {
      current.words.push(word);
      current.start ??= startOf(word);
    }
    previous = word;
  }
  return out;
}
