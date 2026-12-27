// What is sent to the engine to draw a title is what the engine's own schema reads.
import { GraphicRenderRequest } from '@scarlet/shared';
import { describe, expect, it, vi } from 'vitest';
import { drawGraphic, graphicForm } from './render';

const request = {
  options: { name: 'Title: Hi', duration: 4, basedOn: 'med_1', pictures: true, checkTimes: [2] },
  html: '<!doctype html><p>Hi</p>',
};
const done = { missingFonts: [], problems: [], checks: [], width: 1, height: 1 };
const pending = { status: 'rendering', jobId: 'grj_1', queuePosition: 0, elapsedSeconds: 1 };

describe('the render body', () => {
  it('is a multipart form with options the engine accepts, and the page', () => {
    const form = graphicForm(request);
    expect([...form.keys()]).toEqual(['options', 'html']);
    const options = JSON.parse(form.get('options') as string);
    // Strict: a key the engine does not know would be dropped without a word.
    expect(GraphicRenderRequest.strict().parse(options)).toEqual(request.options);
    expect(form.get('html')).toBe(request.html);
  });

  it('sends no page for a saved design', () => {
    const form = graphicForm({
      options: { duration: 3, styleGuideId: 'sty_1', graphicId: 'gfx_1', fields: { name: 'Ada' } },
    });
    expect([...form.keys()]).toEqual(['options']);
    expect(() =>
      GraphicRenderRequest.strict().parse(JSON.parse(form.get('options') as string))
    ).not.toThrow();
  });
});

describe('drawGraphic', () => {
  const engine = () => ({
    startGraphicRender: vi.fn().mockResolvedValue(pending),
    waitGraphicRender: vi.fn().mockResolvedValueOnce(pending).mockResolvedValue(done),
  });

  it('asks for a preview and waits for a queued render', async () => {
    const e = engine();
    const signal = new AbortController().signal;
    await expect(drawGraphic(e, 'p1', request, true, signal)).resolves.toEqual(done);
    expect(e.startGraphicRender).toHaveBeenCalledWith('p1', expect.any(FormData), 30, true);
    expect(e.waitGraphicRender).toHaveBeenCalledTimes(2);
    expect(e.waitGraphicRender).toHaveBeenCalledWith('p1', 'grj_1', 30);
  });

  it('stops asking once it is called off', async () => {
    const e = engine();
    const stop = new AbortController();
    e.startGraphicRender.mockImplementation(async () => {
      stop.abort();
      return pending;
    });
    await expect(drawGraphic(e, 'p1', request, false, stop.signal)).resolves.toBeNull();
    expect(e.waitGraphicRender).not.toHaveBeenCalled();
  });

  it('gives up after a bounded number of waits', async () => {
    const e = engine();
    e.waitGraphicRender = vi.fn().mockResolvedValue(pending);
    const signal = new AbortController().signal;
    await expect(drawGraphic(e, 'p1', request, false, signal)).rejects.toThrow(/too long/);
    expect(e.waitGraphicRender.mock.calls.length).toBeLessThan(50);
  });
});
