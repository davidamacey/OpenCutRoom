// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { failure, fakeServer, job, type Answer } from '#lib/test/fakeServer.js';
import {
  clearRun,
  followJob,
  loadRun,
  memoryLength,
  newRun,
  readSentence,
  reelInstruction,
  runMake,
  saveRun,
  searchPicks,
  type Brief,
  type MakeContext,
  type MakeRun,
  type Source,
} from './make.js';

afterEach(() => {
  vi.unstubAllGlobals();
  localStorage.clear();
});

const brief: Brief = { words: 'Our trip to the sea', seconds: 60, shape: '9:16', music: 'trk1' };
const songFrom = { musicLibrary: 'family' };
const library: Source = {
  kind: 'library',
  library: 'family',
  picks: [
    { image_id: 'a', label: 'Tram', span: null },
    { image_id: 'b', label: 'Waves', span: { start_s: 12, end_s: 18 } },
  ],
};
const item = (image: string, media: string) => ({ media_id: media, source: { image_id: image } });
const both = { items: [item('a', 'm1'), item('b', 'm2')], failed: [], stopped: null };

function routes(more: Record<string, Answer> = {}): Record<string, Answer> {
  return {
    'POST /engine/api/projects': { project: { id: 'p1' } },
    'POST /api/projects/p1/pull': { job: job('j1', 'queued') },
    'GET /api/jobs/j1': job('j1', 'succeeded', both),
    'POST /api/projects/p1/music': { job: job('j2', 'queued') },
    'GET /api/jobs/j2': job('j2', 'succeeded', { media_id: 'm9' }),
    'GET /engine/api/projects/p1/tasks': { tasks: [] },
    'GET /engine/api/skills': {
      skills: [{ id: 'skl_reel', name: 'prompt-reel', description: '', enabled: true }],
    },
    'POST /engine/api/projects/p1/tasks': (sent: { body: unknown }) => ({
      task: {
        ...(sent.body as object),
        id: 't1',
        projectId: 'p1',
        state: 'queued',
        createdAt: '2026-12-27T10:00:00.000Z',
        createdBy: { type: 'human', id: 'u', name: 'S' },
        changeIds: [],
      },
    }),
    ...more,
  };
}

function context(over: Partial<MakeContext> = {}) {
  const seen: MakeRun[] = [];
  const ctx: MakeContext = {
    files: new Map(),
    update: (run) => seen.push(run),
    cancel: new AbortController().signal,
    left: new AbortController().signal,
    model: async () => ({ agent: 'claude', model: 'opus' }),
    follow: followJob,
    ...over,
  };
  return { ctx, seen };
}

describe('reelInstruction', () => {
  const run = newRun(brief, library);

  it('is the skill with the editor words and what was chosen', () => {
    const text = reelInstruction({ ...run, arrived: { a: 'm1', b: 'm2' }, musicMedia: 'm9' });
    expect(text.split('\n')).toEqual([
      '/prompt-reel Our trip to the sea',
      'Make it about 60 seconds long.',
      'Shape it 9:16.',
      'Use the music in media id m9.',
      'The library search matched these spans: media m2 from 12 to 18 s.',
    ]);
  });

  it('says nothing it was not told, and never reads a slash in the words as a command', () => {
    const plain = newRun(
      { words: '/clips the and/or  day /now', seconds: null, shape: 'auto', music: 'none' },
      { kind: 'files', names: ['a.mp4'] }
    );
    expect(reelInstruction(plain)).toBe('/prompt-reel clips the and/or day now\nUse no music.');
  });
});

describe('the library', () => {
  it('reads a sentence as chips and searches with its filters', async () => {
    const understood = {
      q: 'sea',
      filter: { place: ['country:PT'], favourite: true, taken_from: '2026-06-01' },
      chips: [],
      left_out: [],
      unsure: false,
    };
    const { sent } = fakeServer({
      'GET /api/op/understand': understood,
      'GET /api/op/moments': { items: [], next_cursor: null },
    });
    const read = await readSentence('family', 'sea in Portugal', [['drop', 'c1']]);
    expect(read).toMatchObject({ ...understood, plain: false });
    await searchPicks('family', read, null);
    expect(sent[0]!.path).toBe('/api/op/understand?q=sea+in+Portugal&op_project=family&drop=c1');
    const asked = new URL(sent[1]!.path, 'http://x').searchParams;
    expect(Object.fromEntries(asked)).toEqual({
      op_project: 'family',
      q: 'sea',
      place: 'country:PT',
      favourite: 'true',
      taken_from: '2026-06-01',
    });
  });

  it('searches the words as typed where the library cannot read sentences', async () => {
    fakeServer({ 'GET /api/op/understand': failure(502, 'op_error', 'no such route') });
    expect(await readSentence('family', 'sea', [])).toEqual({
      q: 'sea',
      filter: {},
      chips: [],
      left_out: [],
      unsure: false,
      plain: true,
    });
  });

  it('asks for a memory as long as the video', () => {
    expect([null, 30, 60, 120].map(memoryLength)).toEqual([
      'standard',
      'short',
      'standard',
      'long',
    ]);
  });
});

describe('runMake', () => {
  it('makes the project, pulls, adds the song and starts the reel, in that order', async () => {
    const { writes, sent } = fakeServer(routes());
    const done = await runMake(newRun({ ...brief, ...songFrom }, library), context().ctx);
    expect(done).toMatchObject({ projectId: 'p1', footageDone: true, musicMedia: 'm9' });
    expect(done.taskId).toBe('t1');
    expect(done.problem).toBeNull();
    expect(writes()).toEqual([
      'POST /engine/api/projects',
      'POST /api/projects/p1/pull',
      'POST /api/projects/p1/music',
      'POST /engine/api/projects/p1/tasks',
    ]);
    const of = (path: string) => sent.find((s) => s.method === 'POST' && s.path === path)!.body;
    expect(of('/engine/api/projects')).toEqual({
      name: 'Our trip to the sea',
      settings: { aspect: '9:16', width: 1080, height: 1920 },
    });
    expect(of('/api/projects/p1/pull')).toEqual({ op_project: 'family', item_ids: ['a', 'b'] });
    expect(of('/api/projects/p1/music')).toEqual({ op_project: 'family', track_id: 'trk1' });
    expect(of('/engine/api/projects/p1/tasks')).toMatchObject({
      kind: 'edit',
      agent: 'claude',
      model: 'opus',
      context: { skillIds: ['skl_reel'] },
    });
  });

  it('keeps the project when picks do not arrive, says what is missing, and waits', async () => {
    const some = { items: [item('a', 'm1')], failed: [{ image_id: 'b', reason: 'gone' }] };
    const { writes } = fakeServer(
      routes({ 'GET /api/jobs/j1': job('j1', 'succeeded', { ...some, stopped: null }) })
    );
    const stopped = await runMake(newRun(brief, library), context().ctx);
    expect(stopped.problem).toMatchObject({ step: 'footage', missing: ['Waves: gone'] });
    expect(stopped.projectId).toBe('p1');
    expect(stopped.footageDone).toBe(false);
    expect(writes()).toEqual(['POST /engine/api/projects', 'POST /api/projects/p1/pull']);
  });

  it('pulls into the same project when tried again', async () => {
    const { writes } = fakeServer(
      routes({
        'GET /api/jobs/j1': (_: unknown, count: number) =>
          count === 1
            ? job('j1', 'failed', undefined, 'The library did not answer.')
            : job('j1', 'succeeded', both),
      })
    );
    const failed = await runMake(newRun(brief, library), context().ctx);
    expect(failed.problem?.message).toBe('The library did not answer.');
    const done = await runMake({ ...failed, problem: null }, context().ctx);
    expect(done.taskId).toBe('t1');
    expect(writes().filter((w) => w === 'POST /engine/api/projects')).toHaveLength(1);
    expect(writes().filter((w) => w === 'POST /api/projects/p1/pull')).toHaveLength(2);
  });

  it('follows the copy a reload left behind instead of asking again', async () => {
    const { writes } = fakeServer(routes());
    const saved = { ...newRun(brief, library), projectId: 'p1', pullJob: 'j1' };
    const done = await runMake(saved, context().ctx);
    expect(done.taskId).toBe('t1');
    expect(writes()).toEqual(['POST /api/projects/p1/music', 'POST /engine/api/projects/p1/tasks']);
  });

  it('does not start a second reel for one that is already there', async () => {
    const task = {
      id: 't0',
      instruction: '/prompt-reel x',
      context: {},
      projectId: 'p1',
      state: 'running',
    };
    const { writes } = fakeServer(
      routes({ 'GET /engine/api/projects/p1/tasks': { tasks: [task] } })
    );
    const saved = {
      ...newRun({ ...brief, music: 'auto' }, library),
      projectId: 'p1',
      footageDone: true,
    };
    expect((await runMake(saved, context().ctx)).taskId).toBe('t0');
    expect(writes()).toEqual([]);
  });

  it('leaves the run as it is when the page goes, so it can be picked up', async () => {
    fakeServer(routes());
    const left = new AbortController();
    const { ctx } = context({
      left: left.signal,
      follow: async () => {
        left.abort();
        return null;
      },
    });
    const run = await runMake(newRun(brief, library), ctx);
    expect(run).toMatchObject({ pullJob: 'j1', problem: null, footageDone: false });
  });

  it('cancels the copy and goes no further', async () => {
    const cancel = new AbortController();
    const { writes } = fakeServer(
      routes({
        'POST /api/jobs/j1/cancel': {},
        'GET /api/jobs/j1': () => {
          cancel.abort();
          return job('j1', 'cancelled', { items: [item('a', 'm1')], failed: [] });
        },
      })
    );
    const run = await runMake(newRun(brief, library), context({ cancel: cancel.signal }).ctx);
    expect(run.problem).toMatchObject({ step: 'footage' });
    expect(run.problem?.message).toContain('Cancelled');
    expect(run.pullJob).toBeNull();
    expect(run.arrived).toEqual({ a: 'm1' });
    expect(writes()).toEqual([
      'POST /engine/api/projects',
      'POST /api/projects/p1/pull',
      'POST /api/jobs/j1/cancel',
    ]);
  });

  it('takes the song of a files run from the library it was listed from', async () => {
    const { sent } = fakeServer(routes());
    const run = newRun({ ...brief, musicLibrary: 'second' }, { kind: 'files', names: [] });
    await runMake({ ...run, projectId: 'p1', footageDone: true }, context().ctx);
    const body = sent.find((s) => s.path === '/api/projects/p1/music')!.body;
    expect(body).toEqual({ op_project: 'second', track_id: 'trk1' });
  });

  it('uploads chosen files, and asks for those a reload lost', async () => {
    const source: Source = { kind: 'files', names: ['a.mp4', 'b.mp4'] };
    const asked = routes({
      'GET /engine/api/projects/p1/media': { media: [{ id: 'm1', name: 'a.mp4' }] },
      'POST /engine/api/projects/p1/media': { media: { id: 'm2', name: 'b.mp4' } },
    });
    const first = fakeServer(asked);
    const plain = newRun({ ...brief, music: 'auto' }, source);
    const lost = await runMake({ ...plain, projectId: 'p1' }, context().ctx);
    expect(lost.problem).toMatchObject({ step: 'footage', missing: ['b.mp4'] });
    expect(first.writes()).toEqual([]);

    const files = new Map([['b.mp4', new File(['x'], 'b.mp4')]]);
    const done = await runMake({ ...lost, problem: null }, context({ files }).ctx);
    expect(done.arrived).toEqual({ 'a.mp4': 'm1', 'b.mp4': 'm2' });
    expect(done.taskId).toBe('t1');
    expect(first.writes()).toEqual([
      'POST /engine/api/projects/p1/media',
      'POST /engine/api/projects/p1/tasks',
    ]);
  });

  it('keeps the project and waits when no assistant can start the reel', async () => {
    fakeServer(routes());
    const model = async () => {
      throw new Error('No assistant is available. Set one up in Settings.');
    };
    const run = await runMake(newRun(brief, library), context({ model }).ctx);
    expect(run.problem).toMatchObject({
      step: 'reel',
      message: 'No assistant is available. Set one up in Settings.',
    });
    expect(run.footageDone).toBe(true);
  });
});

describe('the saved run', () => {
  it('survives a reload until it is cleared', () => {
    const run = { ...newRun(brief, library), projectId: 'p1' };
    saveRun(run);
    expect(loadRun()).toEqual(run);
    clearRun();
    expect(loadRun()).toBeNull();
    localStorage.setItem('cutroom.make-video', '{"v":99}');
    expect(loadRun()).toBeNull();
  });
});
