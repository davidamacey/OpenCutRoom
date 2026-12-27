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

export interface ParsedSrt {
  cues: Cue[];
  /** Blocks without a timecode, any text or a positive length, and those past the limit. */
  skipped: number;
}

/** The cues of an SRT file. Some programs leave out the index line above the timecodes. */
export function parseSrt(srt: string): ParsedSrt {
  const cues: Cue[] = [];
  const blocks = srt
    .replace(/^\uFEFF/, '')
    .replace(/\r\n?/g, '\n')
    .trim()
    .split(/\n\s*\n/)
    .filter(Boolean);
  for (const block of blocks) {
    if (cues.length === MAX_CUES) break;
    const lines = block.trim().split('\n');
    const at = lines.slice(0, 2).findIndex((line) => TIMES.test(line));
    const time = TIMES.exec(lines[at] ?? '');
    if (!time) continue;
    const start = seconds(time[1], time[2], time[3], time[4]);
    const end = seconds(time[5], time[6], time[7], time[8]);
    const text = lines
      .slice(at + 1)
      .join('\n')
      .replace(/<[^>]+>/g, '')
      .trim();
    if (text && end > start) cues.push({ start, end, text });
  }
  return { cues, skipped: blocks.length - cues.length };
}
