// SubRip import. Ported from OpenLTXUI (run_ltx2 frontend/src/lib/timeline/srt.ts). Writing SRT is not ported:
// the engine serves the cut's captions as .srt itself.

export interface Cue {
  start: number;
  end: number;
  text: string;
}

/** Bounds on an imported file. */
export const MAX_SRT_BYTES = 2_000_000;
export const MAX_CUES = 5000;

const TIMES = /(\d{2}):(\d{2}):(\d{2})[,.](\d{3})\s*-->\s*(\d{2}):(\d{2}):(\d{2})[,.](\d{3})/;

function seconds(h: string, m: string, s: string, ms: string): number {
  return Number(h) * 3600 + Number(m) * 60 + Number(s) + Number(ms) / 1000;
}

/** The cues of an SRT file. A block without a timecode, any text or a positive length is skipped. */
export function parseSrt(srt: string): Cue[] {
  const cues: Cue[] = [];
  const blocks = srt
    .replace(/^\uFEFF/, '')
    .replace(/\r\n?/g, '\n')
    .trim()
    .split(/\n\s*\n/);
  for (const block of blocks) {
    if (cues.length === MAX_CUES) break;
    // An index line, the timecodes, then the text.
    const lines = block.trim().split('\n');
    const time = lines.length >= 3 ? TIMES.exec(lines[1]) : null;
    if (!time) continue;
    const start = seconds(time[1], time[2], time[3], time[4]);
    const end = seconds(time[5], time[6], time[7], time[8]);
    const text = lines
      .slice(2)
      .join('\n')
      .replace(/<[^>]+>/g, '')
      .trim();
    if (text && end > start) cues.push({ start, end, text });
  }
  return cues;
}
