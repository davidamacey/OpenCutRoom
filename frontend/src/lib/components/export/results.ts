// What a finished export job says, from the result the Rust jobs write
// (crates/cutroom-engine/src/exports: FilmResult and HandoffResult).
import { formatBytes, plural } from '#lib/format.js';

interface Film {
  film: string;
  bytes: number;
  ingest: { state: string; message?: string };
  report?: Report;
}

/** The parts of Scarlet's `ExportReport` (`packages/shared/src/api.ts`) the page tells the editor. */
interface Report {
  state: 'ready' | 'measuring' | 'not_exported' | 'unavailable';
  file?: Figures;
  settings?: Figures;
  matches?: Partial<Record<keyof typeof MISMATCHES, boolean>>;
  black?: Stretches;
  frozen?: Stretches;
  problem?: string;
}

interface Figures {
  duration: number;
  frames: number;
  width: number;
  height: number;
  fps: number;
  sampleRate: number | null;
  audioChannels: number | null;
  integratedLufs: number | null;
  truePeakDbtp: number | null;
}

interface Stretches {
  count: number;
  seconds: number;
}

/** What to say of each figure of a file that is not its mix's. */
const MISMATCHES = {
  duration: (file: Figures, mix: Figures) =>
    `The file is ${file.duration} s long; the cut is ${mix.duration} s.`,
  frames: (file: Figures, mix: Figures) =>
    `The file has ${file.frames} frames; the cut has ${mix.frames}.`,
  size: (file: Figures, mix: Figures) =>
    `The picture is ${file.width}x${file.height}; the mix is ${mix.width}x${mix.height}.`,
  fps: (file: Figures, mix: Figures) =>
    `The file runs at ${file.fps} frames a second; the mix at ${mix.fps}.`,
  sound: (file: Figures, mix: Figures) =>
    `The sound is ${file.sampleRate} Hz in ${file.audioChannels} channels; the mix asks for ${mix.sampleRate} Hz in ${mix.audioChannels}.`,
  integratedLufs: (file: Figures, mix: Figures) =>
    `The loudness is ${file.integratedLufs} LUFS; the mix asks for ${mix.integratedLufs} LUFS.`,
  truePeakDbtp: (file: Figures, mix: Figures) =>
    `The true peak is ${file.truePeakDbtp} dBTP, over the mix limit of ${mix.truePeakDbtp} dBTP.`,
};

interface Handoff {
  folder: string;
  mac_folder: string;
  files: number;
  bytes: number;
  processed_audio: boolean | null;
}

const LIBRARY: Record<string, string> = {
  started: 'OpenProcessor is taking it in.',
  left_for_scan:
    'No OpenProcessor key that may write is set up, so it waits for OpenProcessor to scan the films folder.',
};

const stretches = (count: number, one: string, many: string) =>
  `${count} ${count === 1 ? one : many}`;

/** What is wrong with a written film, or could not be checked. */
function filmWarnings({ report }: Film): string[] {
  if (!report) return [];
  if (report.state === 'measuring') {
    return ['The file was not checked: the engine was still measuring it.'];
  }
  if (report.state !== 'ready') {
    return [`The file was not checked: ${report.problem ?? 'the engine could not read it.'}`];
  }
  const { file, settings, matches, black, problem } = report;
  const warnings = [];
  for (const [key, say] of Object.entries(MISMATCHES)) {
    if (matches?.[key as keyof typeof MISMATCHES] === false && file && settings) {
      warnings.push(say(file, settings));
    }
  }
  if (black?.count) {
    const found = stretches(black.count, 'stretch', 'stretches');
    warnings.push(`${found} of black, ${black.seconds} s in all.`);
  }
  if (problem) warnings.push(problem);
  return warnings;
}

function reportLines(film: Film): string[] {
  const { report } = film;
  if (report?.state !== 'ready') return [];
  const lines = [];
  if (!filmWarnings(film).length) {
    lines.push('Checked: the length, picture and sound of the file match the mix.');
  }
  if (report.frozen?.count) {
    const { count, seconds } = report.frozen;
    const held = stretches(count, 'stretch holds', 'stretches hold');
    lines.push(`${held} still, ${seconds} s in all, as stills and freeze frames do.`);
  }
  return lines;
}

function filmLines(result: Film): string[] {
  const { film, bytes, ingest } = result;
  const lines = [`Saved ${film} (${formatBytes(bytes)}) in the films folder.`];
  if (ingest.state === 'failed') {
    lines.push(`OpenProcessor did not take it: ${ingest.message}. The film is saved.`);
  } else if (LIBRARY[ingest.state]) {
    lines.push(LIBRARY[ingest.state]);
  }
  return [...lines, ...reportLines(result)];
}

function handoffLines(handoff: Handoff): string[] {
  const { folder, mac_folder, files, bytes, processed_audio } = handoff;
  const lines = [
    `Wrote ${folder} in the exports folder: ${plural(files, 'file')}, ${formatBytes(bytes)} of media.`,
    `On the Mac, open the .fcpxml file in ${mac_folder}`,
  ];
  if (processed_audio === false) {
    lines.push('The timeline is silent, so there is no processed audio.');
  }
  return lines;
}

/** What of a finished job's result needs the editor's eye. */
export function resultWarnings(result: unknown): string[] {
  if (!result || typeof result !== 'object' || !('film' in result)) return [];
  return filmWarnings(result as Film);
}

export function resultLines(result: unknown): string[] {
  if (!result || typeof result !== 'object') return [];
  if ('film' in result) return filmLines(result as Film);
  if ('mac_folder' in result) return handoffLines(result as Handoff);
  return [];
}
