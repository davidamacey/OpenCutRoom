import type { Render } from '@scarlet/shared';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { RenderRun } from './renderRun.svelte';

vi.mock('#lib/engine/client.js', () => ({
  engine: {},
  engineError: (e: Error) => e.message,
}));

const render = (state: Render['state'], progress = 0) =>
  ({ id: 'rnd_1', state, progress }) as Render;

const engine = {
  requestRender: vi.fn(),
  waitForRender: vi.fn(),
  releaseRender: vi.fn(),
};
const body = { kind: 'export' as const, version: 'v7', quality: 'delivery' as const };

beforeEach(() => {
  engine.requestRender.mockReset().mockResolvedValue({ render: render('queued') });
  engine.waitForRender.mockReset();
  engine.releaseRender.mockReset().mockResolvedValue(undefined);
});

describe('RenderRun', () => {
  it('owns the render and waits on the engine until it is over', async () => {
    engine.waitForRender
      .mockResolvedValueOnce({ render: render('running', 0.5), waited: true })
      .mockResolvedValueOnce({ render: render('done', 1), waited: true });
    const run = new RenderRun(engine);

    await run.start('p1', body);
    await vi.waitFor(() => expect(run.render?.state).toBe('done'));

    const [projectId, sent] = engine.requestRender.mock.calls[0]!;
    expect(projectId).toBe('p1');
    expect(sent).toEqual({ ...body, owner: expect.stringMatching(/^[\da-f-]{36}$/) });
    expect(run.active).toBe(false);
    expect(engine.waitForRender).toHaveBeenCalledTimes(2);
  });

  it('cancels by giving up its ownership', async () => {
    engine.waitForRender.mockReturnValue(new Promise(() => {}));
    const run = new RenderRun(engine);
    await run.start('p1', body);

    await run.cancel();

    const owner = engine.requestRender.mock.calls[0]![1].owner;
    expect(engine.releaseRender).toHaveBeenCalledWith('rnd_1', owner);
    expect(run.render).toBeNull();
    expect(run.active).toBe(false);
  });

  it('says why it could not start', async () => {
    engine.requestRender.mockRejectedValue(new Error('No encoder.'));
    const run = new RenderRun(engine);

    await run.start('p1', body);

    expect(run.error).toBe('No encoder.');
    expect(run.active).toBe(false);
  });
});
