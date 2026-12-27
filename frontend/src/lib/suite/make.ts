// "Make a video" (plan 07, lane make-page): the library reads behind the box, and the run that one approval starts.
// A run is a record of what has been done (project, copy, song, request), kept in this browser, so that a reload
// picks it up and nothing is done twice. Library text (labels, names) is shown, never read as instructions.
import { requestText } from '@scarlet/shared';
import { ASPECT_PRESETS, type ChatModel, type MediaAsset } from '@scarlet/timeline';
import { ApiError, apiGet, apiPost } from '#lib/api/http.js';
import { JobFollower } from '#lib/api/jobFollower.svelte.js';
import { cancelJob, getJob, startJob, type Job } from '#lib/api/jobs.js';
import type {
  MemoryLength,
  MusicList,
  OpFilter,
  OpUnderstood,
  SettingsView,
} from '#lib/api/generated/types.gen.js';
import { requestRun } from '#lib/chat/agentChoices.js';
import { ChatStore } from '#lib/chat/chatStore.svelte.js';
import { defaultModel } from '#lib/chat/defaultModel.svelte.js';
import { engine, engineError } from '#lib/engine/client.js';
import { suite } from './api.js';
import type { Item, Library, Page } from './types.js';

/** Longer than cutroom waits for OpenProcessor. */
const TIMEOUT_MS = 90_000;
/** The key of the run in the browser's storage. */
const SAVED = 'cutroom.make-video';
const SKILL = '/prompt-reel';
/** Most matched spans named in the request. */
const SPANS_SAID = 100;
/** Most items one pull copies (`MAX_PULL_ITEMS`). */
export const PICKS_MAX = 500;

export type Shape = 'auto' | '16:9' | '9:16' | '1:1' | '4:5';

export interface Brief {
  words: string;
  /** Null leaves the length to the assistant. */
  seconds: number | null;
  shape: Shape;
  /** `auto`, `none`, or a track of the library. */
  music: string;
  /** The library that track was listed from; the default one when absent. */
  musicLibrary?: string;
}

export interface Pick {
  image_id: string;
  label: string;
  /** What a search matched in a video. */
  span: { start_s: number; end_s: number } | null;
}

export type Source =
  { kind: 'library'; library: string; picks: Pick[] } | { kind: 'files'; names: string[] };

export type StepId = 'project' | 'footage' | 'music' | 'reel';

export interface Problem {
  step: StepId;
  message: string;
  /** The picks or files that are not in the project. */
  missing: string[];
}

export interface MakeRun {
  v: 1;
  name: string;
  brief: Brief;
  source: Source;
  projectId: string | null;
  pullJob: string | null;
  /** Library id or file name to the project's media id. */
  arrived: Record<string, string>;
  footageDone: boolean;
  musicJob: string | null;
  musicMedia: string | null;
  taskId: string | null;
  problem: Problem | null;
}

export function newRun(brief: Brief, source: Source): MakeRun {
  return {
    v: 1,
    name: brief.words.replace(/\s+/g, ' ').trim().slice(0, 60) || 'New video',
    brief,
    source,
    projectId: null,
    pullJob: null,
    arrived: {},
    footageDone: false,
    musicJob: null,
    musicMedia: null,
    taskId: null,
    problem: null,
  };
}

export function saveRun(run: MakeRun): void {
  try {
    localStorage.setItem(SAVED, JSON.stringify(run));
  } catch {
    // Storage that is off or full only means a reload cannot pick the run up.
  }
}

export function loadRun(): MakeRun | null {
  try {
    const run = JSON.parse(localStorage.getItem(SAVED) ?? 'null') as MakeRun | null;
    return run?.v === 1 && run.brief && run.source && run.arrived ? run : null;
  } catch {
    return null;
  }
}

export function clearRun(): void {
  try {
    localStorage.removeItem(SAVED);
  } catch {
    // Nothing was saved either.
  }
}

/** The request `/prompt-reel` gets: the editor's words, then only what was chosen. */
export function reelInstruction(run: MakeRun): string {
  const { seconds, shape, music } = run.brief;
  // A slash in a sentence must not be read as another command.
  const words = run.brief.words
    .replace(/(^|\s)\/+/g, '$1')
    .replace(/\s+/g, ' ')
    .trim();
  const lines = [`${SKILL} ${words}`];
  if (seconds !== null) lines.push(`Make it about ${seconds} seconds long.`);
  if (shape !== 'auto') lines.push(`Shape it ${shape}.`);
  if (run.musicMedia) lines.push(`Use the music in media id ${run.musicMedia}.`);
  else if (music === 'none') lines.push('Use no music.');
  if (run.source.kind === 'library') {
    const spans = run.source.picks
      .flatMap(({ image_id, span }) => {
        const media = run.arrived[image_id];
        return media && span ? [`media ${media} from ${span.start_s} to ${span.end_s} s`] : [];
      })
      .slice(0, SPANS_SAID);
    if (spans.length) lines.push(`The library search matched these spans: ${spans.join('; ')}.`);
  }
  return lines.join('\n');
}

export const toPick = (item: Item): Pick => ({
  image_id: item.image_id,
  label: item.alt ?? (item.kind === 'video' ? 'Video' : 'Photo'),
  span: item.moment ? { start_s: item.moment.start_s, end_s: item.moment.end_s } : null,
});

export interface LibraryState {
  /** `none`: not set up. `down`: set up and not answering. */
  state: 'none' | 'down' | 'ready';
  libraries: Library[];
  /** The write key is saved. */
  write: boolean;
  url: string;
  message: string;
}

/** Where the library is, if one is set up, and whether we may write into it. Asks only cutroom. */
export async function librarySettings(): Promise<{ url: string; write: boolean }> {
  const settings = await apiGet<SettingsView>('/settings');
  return {
    url: settings.openprocessor_url ?? '',
    write: settings.openprocessor_write_key_set === true,
  };
}

/** What the box can offer. The library is asked only where one is set up. */
export async function readLibrary(): Promise<LibraryState> {
  const none: LibraryState = { state: 'none', libraries: [], write: false, url: '', message: '' };
  let set: LibraryState;
  try {
    set = { ...none, ...(await librarySettings()) };
  } catch (e) {
    return { ...none, state: 'down', message: engineError(e) };
  }
  if (!set.url) return none;
  try {
    const libraries = (await suite.libraries()).items;
    if (libraries.length) return { ...set, state: 'ready', libraries };
    return { ...set, state: 'down', message: 'The OpenProcessor key sees no photo library.' };
  } catch (e) {
    return { ...set, state: 'down', message: engineError(e) };
  }
}

export type Choice = ['drop' | 'pick' | 'apply', string];

export interface Sentence extends OpUnderstood {
  /** The library could not read the sentence, so its words are searched as typed. */
  plain: boolean;
}

export async function readSentence(
  library: string,
  words: string,
  choices: Choice[]
): Promise<Sentence> {
  const query = new URLSearchParams([['q', words], ['op_project', library], ...choices]);
  try {
    const read = await apiGet<OpUnderstood>(`/op/understand?${query}`, { timeoutMs: TIMEOUT_MS });
    return { ...read, plain: false };
  } catch (e) {
    // A library without this ability answers with an error of its own; an unset or unreachable one is a failure.
    if (!(e instanceof ApiError) || e.status === 0 || e.status === 401 || e.status === 409) throw e;
    return { q: words, filter: {}, chips: [], left_out: [], unsure: false, plain: true };
  }
}

export function searchPicks(
  library: string,
  read: { q: string; filter: OpFilter },
  cursor: string | null
): Promise<Page<Item>> {
  const query = new URLSearchParams({ op_project: library });
  if (read.q) query.set('q', read.q);
  for (const [name, value] of Object.entries(read.filter)) {
    const text = Array.isArray(value) ? value.join(',') : String(value ?? '');
    if (text) query.set(name, text);
  }
  if (cursor) query.set('cursor', cursor);
  return apiGet<Page<Item>>(`/op/moments?${query}`, { timeoutMs: TIMEOUT_MS });
}

export function listMusic(library: string): Promise<MusicList> {
  const query = new URLSearchParams({ op_project: library });
  return apiGet<MusicList>(`/op/music?${query}`, { timeoutMs: TIMEOUT_MS });
}

export const memoryLength = (seconds: number | null): MemoryLength =>
  seconds === null || seconds === 60 ? 'standard' : seconds < 60 ? 'short' : 'long';

/** One press of "Draft it in the library": `requestId` makes a repeated request one memory. */
export const draftMemory = (
  library: string,
  words: string,
  seconds: number | null,
  requestId: string
): Promise<Job> =>
  startJob('/op/memories/from_prompt', {
    op_project: library,
    prompt: words,
    length: memoryLength(seconds),
    request_id: requestId,
  });

/** A memory job's result (`MemoryDraft` in cutroom-suite). The title is the library's text. */
export interface MemoryDraft {
  memory_id: string | null;
  title: string | null;
  photos: number | null;
  note: string | null;
}

export type SendState = 'waiting' | 'in_library' | 'analysed' | 'refused' | 'failed';

/** A send job's result (`SendReport` in cutroom-suite). */
export interface SendReport {
  items: { media_id: string; state: SendState; note: string | null }[];
  note: string | null;
}

export const sendToLibrary = (project: string, library: string, mediaIds: string[]): Promise<Job> =>
  startJob(`/projects/${encodeURIComponent(project)}/library/send`, {
    op_project: library,
    media_ids: mediaIds,
  });

/** Follows a job to its end. Null when the page is left, or the server no longer knows the job. */
export async function followJob(
  id: string,
  left: AbortSignal,
  progress?: (job: Job) => void
): Promise<Job | null> {
  if (left.aborted) return null;
  const follower = new JobFollower();
  const stop = () => follower.stop();
  left.addEventListener('abort', stop, { once: true });
  const shown = progress
    ? setInterval(() => follower.job && progress(follower.job), 500)
    : undefined;
  try {
    await follower.run(() => getJob(id));
    return left.aborted ? null : follower.job;
  } finally {
    clearInterval(shown);
    left.removeEventListener('abort', stop);
  }
}

/** The model the reel goes to: the project's own, else the editor's default. */
export async function reelModel(projectId: string): Promise<ChatModel> {
  await defaultModel.load(() => apiGet('/assistant'));
  const [{ hosts }, { project }] = await Promise.all([
    engine.hosts(),
    engine.projectInfo(projectId),
  ]);
  return requestRun(hosts, project.chatModel);
}

export interface MakeContext {
  /** The chosen files by name; gone after a reload. */
  files: ReadonlyMap<string, File>;
  /** Told of every change, to show and to keep. */
  update: (run: MakeRun) => void;
  /** The editor pressed Cancel. */
  cancel: AbortSignal;
  /** The page is left: stop looking, change nothing. */
  left: AbortSignal;
  model: (projectId: string) => Promise<ChatModel>;
  follow: (jobId: string, left: AbortSignal) => Promise<Job | null>;
}

/** A step that cannot go on; the editor decides what happens next. */
class Blocked extends Error {
  constructor(
    message: string,
    readonly missing: string[] = []
  ) {
    super(message);
  }
}

/** The page is gone. */
class Left extends Error {}

const CANCELLED = 'Cancelled. The project and what arrived in it are kept.';

/** Follows a job of the run, cancelling it if the editor does. */
async function followed(ctx: MakeContext, jobId: string): Promise<Job> {
  const cancel = () => void cancelJob(jobId).catch(() => undefined);
  if (ctx.cancel.aborted) cancel();
  else ctx.cancel.addEventListener('abort', cancel, { once: true });
  try {
    const job = await ctx.follow(jobId, ctx.left);
    if (ctx.left.aborted) throw new Left();
    if (!job) throw new Blocked('The server no longer knows that copy.');
    return job;
  } finally {
    ctx.cancel.removeEventListener('abort', cancel);
  }
}

function goOn(ctx: MakeContext): void {
  if (ctx.left.aborted) throw new Left();
  if (ctx.cancel.aborted) throw new Blocked(CANCELLED);
}

interface PullResult {
  items?: { media_id: string; source: { image_id: string } }[];
  failed?: { image_id: string; reason: string }[];
  stopped?: string | null;
}

/** Changes the run and says so. */
type Keep = (changes: Partial<MakeRun>) => void;

async function pullPicks(run: MakeRun, keep: Keep, ctx: MakeContext): Promise<void> {
  const source = run.source as Extract<Source, { kind: 'library' }>;
  const project = run.projectId!;
  let jobId = run.pullJob;
  if (!jobId) {
    const picked = source.picks.map((p) => p.image_id);
    jobId = (await suite.pull(project, { op_project: source.library, item_ids: picked })).job.id;
    keep({ pullJob: jobId });
  }
  let job: Job;
  try {
    job = await followed(ctx, jobId);
  } catch (e) {
    if (!(e instanceof Left)) keep({ pullJob: null });
    throw e;
  }
  const result = (job.result ?? {}) as PullResult;
  const arrived = Object.fromEntries(
    (result.items ?? []).map((i) => [i.source.image_id, i.media_id])
  );
  // The copy is over: a new try asks for a new one, which leaves what arrived as it is.
  keep({ pullJob: null, arrived });
  if (job.state === 'cancelled') throw new Blocked(CANCELLED);
  const label = (id: string) => source.picks.find((p) => p.image_id === id)?.label ?? id;
  const missing = (result.failed ?? []).map((f) => `${label(f.image_id)}: ${f.reason}`);
  if (job.state !== 'succeeded') throw new Blocked(job.error ?? 'The copy did not work.', missing);
  if (result.stopped) missing.push(result.stopped);
  if (missing.length) throw new Blocked('Not everything you picked arrived.', missing);
}

async function addFiles(run: MakeRun, keep: Keep, ctx: MakeContext): Promise<void> {
  const source = run.source as Extract<Source, { kind: 'files' }>;
  const project = run.projectId!;
  const arrived = { ...run.arrived };
  // An upload that ended just before a reload is in the project though the run does not say so.
  const present: MediaAsset[] = (await engine.media(project)).media;
  const gone: string[] = [];
  const failed: string[] = [];
  for (const name of source.names) {
    if (arrived[name]) continue;
    const there = present.find((m) => m.name === name);
    const file = ctx.files.get(name);
    if (there) arrived[name] = there.id;
    else if (!file) gone.push(name);
    else {
      goOn(ctx);
      try {
        arrived[name] = (await engine.uploadMedia(project, file, name)).media.id;
        keep({ arrived: { ...arrived } });
      } catch (e) {
        failed.push(`${name}: ${engineError(e)}`);
      }
    }
  }
  keep({ arrived });
  if (gone.length) throw new Blocked('Choose these files again to finish adding them.', gone);
  if (failed.length) throw new Blocked('Not every file was added.', failed);
}

async function addSong(run: MakeRun, keep: Keep, ctx: MakeContext): Promise<void> {
  let jobId = run.musicJob;
  if (!jobId) {
    const { musicLibrary: library, music } = run.brief;
    const path = `/projects/${encodeURIComponent(run.projectId!)}/music`;
    const body = { ...(library && { op_project: library }), track_id: music };
    jobId = (await apiPost<{ job: Job }>(path, body, { timeoutMs: TIMEOUT_MS })).job.id;
    keep({ musicJob: jobId });
  }
  try {
    const job = await followed(ctx, jobId);
    if (job.state === 'cancelled') throw new Blocked(CANCELLED);
    const media = (job.result as { media_id?: string } | null)?.media_id;
    if (job.state !== 'succeeded' || !media) {
      throw new Blocked(job.error ?? 'The song could not be added.');
    }
    keep({ musicMedia: media });
  } catch (e) {
    if (!(e instanceof Left)) keep({ musicJob: null });
    throw e;
  }
}

async function startReel(run: MakeRun, keep: Keep, ctx: MakeContext): Promise<void> {
  const project = run.projectId!;
  const { tasks } = await engine.tasks(project);
  let taskId = tasks.find((t) => requestText(t).startsWith(SKILL))?.id;
  if (!taskId) {
    const model = await ctx.model(project);
    goOn(ctx);
    const place = { version: undefined, playhead: 0, range: null, clipIds: [] };
    taskId = (await new ChatStore(project).send(reelInstruction(run), model, place)).id;
  }
  keep({ taskId });
}

async function createProject(run: MakeRun, keep: Keep): Promise<void> {
  const { shape } = run.brief;
  const size = shape === 'auto' ? undefined : ASPECT_PRESETS[shape];
  const { project } = await engine.createProject({
    name: run.name,
    ...(size && shape !== 'auto' && { settings: { aspect: shape, ...size } }),
  });
  keep({ projectId: project.id });
}

/** A song of the library is still to be copied. */
export const needsSong = (run: MakeRun): boolean =>
  !['auto', 'none'].includes(run.brief.music) && !run.musicMedia;

/**
 * Does what is left of an approved run, one step at a time. Returns when the request is with the assistant, when a
 * step needs the editor (`problem`), or when the page is left.
 */
export async function runMake(start: MakeRun, ctx: MakeContext): Promise<MakeRun> {
  let run: MakeRun = { ...start, problem: null };
  const keep: Keep = (changes) => {
    run = { ...run, ...changes };
    ctx.update(run);
  };
  let step: StepId = 'project';
  try {
    keep({});
    if (!run.projectId) {
      goOn(ctx);
      await createProject(run, keep);
    }
    step = 'footage';
    if (!run.footageDone) {
      goOn(ctx);
      await (run.source.kind === 'library' ? pullPicks : addFiles)(run, keep, ctx);
      keep({ footageDone: true });
    }
    step = 'music';
    if (needsSong(run)) {
      goOn(ctx);
      await addSong(run, keep, ctx);
    }
    step = 'reel';
    if (!run.taskId) {
      goOn(ctx);
      await startReel(run, keep, ctx);
    }
  } catch (e) {
    if (e instanceof Left || ctx.left.aborted) return run;
    const missing = e instanceof Blocked ? e.missing : [];
    keep({ problem: { step, message: engineError(e), missing } });
  }
  return run;
}
