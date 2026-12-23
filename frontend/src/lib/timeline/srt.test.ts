import { describe, expect, it } from 'vitest';
import { MAX_CUES, parseSrt } from './srt';

const SRT = `\uFEFF1\r
00:00:01,000 --> 00:00:04,500\r
Hello <i>world</i>\r
second line\r
\r
2\r
01:02:05.250 --> 01:02:08.000\r
Later\r
`;

describe('parseSrt', () => {
  it('reads timecodes, joins lines and strips tags, with a BOM and CRLF', () => {
    expect(parseSrt(SRT)).toEqual([
      { start: 1, end: 4.5, text: 'Hello world\nsecond line' },
      { start: 3725.25, end: 3728, text: 'Later' },
    ]);
  });

  it('skips blocks with no timecode, no text or an end before the start', () => {
    const bad = [
      '1\nnot a time\ntext',
      '2\n00:00:01,000 --> 00:00:02,000\n<b></b>',
      '3\n00:00:05,000 --> 00:00:04,000\nbackwards',
    ].join('\n\n');
    expect(parseSrt(bad)).toEqual([]);
  });

  it('stops at the cue limit', () => {
    const many = Array.from(
      { length: MAX_CUES + 5 },
      (_, i) => `${i}\n00:00:01,000 --> 00:00:02,000\nx`
    ).join('\n\n');
    expect(parseSrt(many)).toHaveLength(MAX_CUES);
  });
});
