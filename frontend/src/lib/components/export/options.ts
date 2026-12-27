// What the engine's custom export (`POST /projects/:id/renders`, `kind: "export"`) is asked for. The engine's own
// request schema decides which settings a format takes and refuses bad ones; what is left blank is not sent, so the
// engine's defaults apply.
import { RenderRequest } from '@scarlet/shared';
import {
  EXPORT_EXTENSIONS,
  snapToFrame,
  type ExportFormat,
  type TimeRange,
} from '@scarlet/timeline';
import { formatTimestamp, parseTimestamp } from '#lib/format.js';
import type { Branch } from '#lib/mixes/mixes.js';

export interface Preset {
  id: string;
  label: string;
  hint: string;
  /** Left out, the engine's own: H.264 in an MP4. */
  format?: ExportFormat;
  quality: 'preview' | 'delivery';
  bestQuality?: true;
}

const preset = (
  id: string,
  label: string,
  hint: string,
  over: Partial<Pick<Preset, 'format' | 'quality' | 'bestQuality'>> = {}
): Preset => ({ id, label, hint, quality: 'delivery', ...over });
const format = (id: ExportFormat, label: string, hint: string) =>
  preset(id, label, hint, { format: id });

export const PRESETS: readonly Preset[] = [
  preset(
    'share',
    'Video to share (MP4)',
    'H.264. Looks the same as the original, and plays everywhere.'
  ),
  preset('draft', 'Small draft (MP4)', 'A smaller file with a softer picture.', {
    quality: 'preview',
  }),
  preset('original', 'Original quality (MP4)', 'Matches the footage and keeps HDR. A large file.', {
    bestQuality: true,
  }),
  format('h265', 'H.265 (MP4)', 'Smaller than H.264; older devices may not play it.'),
  format('av1', 'AV1 (MP4)', 'The smallest files; slow to make.'),
  format('prores422', 'ProRes 422 (MOV)', 'For more editing or grading.'),
  format(
    'prores422hq',
    'ProRes 422 HQ (MOV)',
    'For more editing or grading, at a higher data rate.'
  ),
  format('dnxhr', 'DNxHR (MOV)', 'For editing in Avid or Resolve.'),
  format('gif', 'Animated GIF', 'No sound. At most 50 frames a second.'),
  format('png', 'PNG images (TAR)', 'Every frame as a picture, packed into one file.'),
  format('wav', 'Sound only (WAV)', 'The mix, uncompressed.'),
  format('aac', 'Sound only (M4A)', 'The mix, compressed.'),
];

export interface ExportForm {
  preset: string;
  /** Numbers as typed; blank leaves the engine's own. */
  height: string;
  fps: string;
  videoBitrateKbps: string;
  crf: string;
  omitCaptions: boolean;
  /** Timecodes; both blank exports the whole video. */
  from: string;
  to: string;
}

export const blankForm = (): ExportForm => ({
  preset: PRESETS[0]!.id,
  height: '',
  fps: '',
  videoBitrateKbps: '',
  crf: '',
  omitCaptions: false,
  from: '',
  to: '',
});

export const presetOf = (id: string): Preset => PRESETS.find((p) => p.id === id) ?? PRESETS[0]!;

const takes = (format: ExportFormat, option: Record<string, number>) =>
  RenderRequest.shape.exportOptions.safeParse({ format, ...option }).success;

/** Which settings a format takes, asked of the engine's schema. A format with no frame rate has no picture. */
export function offers(format: ExportFormat) {
  const fps = takes(format, { fps: 30 });
  return {
    picture: fps,
    fps,
    bitrate: takes(format, { videoBitrateKbps: 8000 }),
    crf: takes(format, { crf: 20 }),
  };
}

const FIELDS: Record<string, string> = {
  height: 'Height',
  fps: 'Frame rate',
  videoBitrateKbps: 'Bitrate',
  crf: 'Quality',
  range: 'Range',
};

export type ExportBody = Partial<RenderRequest>;
export type MadeRequest = { ok: true; body: ExportBody } | { ok: false; message: string };

/** The marked stretch, or nothing for the whole video; a string says why it cannot be read. */
function rangeOf(
  form: Pick<ExportForm, 'from' | 'to'>,
  duration: number
): TimeRange | string | undefined {
  if (!form.from.trim() && !form.to.trim()) return undefined;
  const start = form.from.trim() ? parseTimestamp(form.from) : 0;
  const end = form.to.trim() ? parseTimestamp(form.to) : duration;
  if (start === null || end === null) return 'Range: write times as 83.4 or 1:23.4.';
  if (Math.min(end, duration) <= start) return 'Range: the end must come after the start.';
  return { start, end: Math.min(end, duration) };
}

/**
 * The chosen range as the engine cuts the video to it, on whole frames, for files it does not snap itself (captions);
 * nothing for the whole video, and a string that says why it cannot be used.
 */
export function frameRange(
  form: Pick<ExportForm, 'from' | 'to'>,
  fps: number,
  duration: number
): TimeRange | string | undefined {
  const range = rangeOf(form, duration);
  if (typeof range !== 'object') return range;
  const start = snapToFrame(range.start, fps);
  const end = snapToFrame(range.end, fps);
  return end > start ? { start, end } : 'Range: choose at least one frame within the video.';
}

/** The render request for `form` on `version`, a video `duration` seconds long. */
export function exportRequest(form: ExportForm, version: string, duration: number): MadeRequest {
  const { format, quality, bestQuality } = presetOf(form.preset);
  const offered = offers(format ?? 'h264');
  const typed = (value: string, taken: boolean) =>
    taken && value.trim() ? Number(value) : undefined;
  const options = Object.fromEntries(
    Object.entries({
      format,
      bestQuality,
      height: typed(form.height, offered.picture),
      fps: typed(form.fps, offered.fps),
      videoBitrateKbps: typed(form.videoBitrateKbps, offered.bitrate),
      crf: typed(form.crf, offered.crf),
      omitCaptions: (offered.picture && form.omitCaptions) || undefined,
    }).filter(([, value]) => value !== undefined)
  );
  const range = rangeOf(form, duration);
  if (typeof range === 'string') return { ok: false, message: range };
  const body: ExportBody = {
    kind: 'export',
    version,
    quality,
    ...(range && { range }),
    ...(Object.keys(options).length && { exportOptions: options }),
  };
  const checked = RenderRequest.safeParse(body);
  if (checked.success) return { ok: true, body };
  const issue = checked.error.issues[0]!;
  const field = FIELDS[String(issue.path.at(-1))] ?? 'Export';
  return { ok: false, message: `${field}: ${issue.message}` };
}

export function downloadName(project: string, version: string, format: ExportFormat): string {
  const name = project.trim().replace(/[\p{Cc}/\\:*?"<>|]+/gu, '_') || 'export';
  return `${name}-${version}.${EXPORT_EXTENSIONS[format]}`;
}

/** The frame on screen at `time`, held inside the video. */
export function stillFrame(time: number, fps: number, duration: number): number {
  const last = Math.max(0, Math.ceil(duration * fps - 1e-6) - 1);
  return Math.min(last, Math.max(0, Math.floor(time * fps + 1e-6)));
}

/** The editor's playhead and marks, carried to the export page. */
export function exportQuery(playhead: number, range: TimeRange | null): string {
  const seconds = (time: number) => String(Math.round(time * 1000) / 1000);
  return new URLSearchParams({
    at: seconds(playhead),
    ...(range && { in: seconds(range.start), out: seconds(range.end) }),
  }).toString();
}

export function timesFrom(params: Pick<URLSearchParams, 'get'>): {
  at: string;
  from: string;
  to: string;
} {
  const time = (key: string) => {
    const value = params.get(key);
    const seconds = value === null ? null : parseTimestamp(value);
    return seconds === null ? '' : formatTimestamp(seconds);
  };
  return { at: time('at') || formatTimestamp(0), from: time('in'), to: time('out') };
}

/** The mixes other than the open one, as the film card offers them. */
export function filmChoices(
  branches: readonly Branch[],
  open: string
): { name: string; head: string | null; shape: string }[] {
  return branches
    .filter((b) => b.name !== open)
    .map(({ name, head, settings }) => ({
      name,
      head,
      // An engine that lists no settings draws the mix with the project's.
      shape: settings ? (settings.aspect ?? `${settings.width}x${settings.height}`) : '',
    }));
}
