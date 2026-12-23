// What a finished export job says, from the result the Rust jobs write
// (crates/cutroom-engine/src/exports: FilmResult and HandoffResult).
import { formatBytes, plural } from '#lib/format.js';

interface Film {
  film: string;
  bytes: number;
  ingest: { state: string; message?: string };
}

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

function filmLines({ film, bytes, ingest }: Film): string[] {
  const lines = [`Saved ${film} (${formatBytes(bytes)}) in the films folder.`];
  if (ingest.state === 'failed') {
    lines.push(`OpenProcessor did not take it: ${ingest.message}. The film is saved.`);
  } else if (LIBRARY[ingest.state]) {
    lines.push(LIBRARY[ingest.state]);
  }
  return lines;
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

export function resultLines(result: unknown): string[] {
  if (!result || typeof result !== 'object') return [];
  if ('film' in result) return filmLines(result as Film);
  if ('mac_folder' in result) return handoffLines(result as Handoff);
  return [];
}
