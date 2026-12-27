// Importing an SRT file. When the timeline has captions already, the editor is asked whether to replace them: adding
// the same file twice would show every caption double.
import { plural } from '#lib/format.js';
import { toast } from '#lib/stores/toast.svelte.js';
import type { TimelineController } from './controller.svelte';
import { captionImportOps, captionTrack } from './edits';
import { MAX_CUES, MAX_SRT_BYTES, parseSrt, type ParsedSrt } from './srt';

/** A file read, waiting for the answer. */
export interface CaptionImport extends ParsedSrt {
  /** How many captions the timeline has. */
  existing: number;
}

export async function importSrt(controller: TimelineController, file: File): Promise<void> {
  if (file.size > MAX_SRT_BYTES) {
    toast.error('This subtitle file is too large to import.');
    return;
  }
  const parsed = parseSrt(await file.text());
  if (!parsed.cues.length) {
    toast.error('No captions found in this file.');
    return;
  }
  const base = controller.base ?? (await controller.ensureTimeline());
  if (!base) return;
  const existing = captionTrack(base)?.clips.length ?? 0;
  if (existing) controller.captionImport = { ...parsed, existing };
  else await addCaptions(controller, parsed, false);
}

/** The answer: `replace` the captions there are, or add to them. */
export async function finishCaptionImport(
  controller: TimelineController,
  replace: boolean
): Promise<void> {
  const waiting = controller.captionImport;
  controller.captionImport = null;
  if (waiting) await addCaptions(controller, waiting, replace);
}

async function addCaptions(
  controller: TimelineController,
  { cues, skipped }: ParsedSrt,
  replace: boolean
): Promise<void> {
  const { base } = controller;
  if (!base) return;
  const ops = captionImportOps(base, cues, replace);
  const saved = await controller.commit(ops, replace ? 'Replace captions' : 'Import captions');
  if (!saved || !skipped) return;
  const were = `${plural(skipped, 'block')} ${skipped === 1 ? 'was' : 'were'} skipped`;
  toast.info(
    `Imported ${plural(cues.length, 'caption')}. ${were}: no times, no text, an end before its start, or past the ` +
      `first ${MAX_CUES.toLocaleString('en')}.`
  );
}
