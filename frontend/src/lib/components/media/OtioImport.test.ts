// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import OtioImport from './OtioImport.svelte';

const fetchMock = vi.fn<typeof fetch>();
const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

beforeEach(() => vi.stubGlobal('fetch', fetchMock));
afterEach(() => {
  fetchMock.mockReset();
  vi.unstubAllGlobals();
});

function choose(el: HTMLElement, text: string) {
  const input = el.querySelector<HTMLInputElement>('input[type="file"]')!;
  Object.defineProperty(input, 'files', {
    configurable: true,
    value: [new File([text], 'cut.otio')],
  });
  input.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
}

describe('OtioImport', () => {
  it('sends the file to the engine as a change to review', async () => {
    fetchMock.mockResolvedValue(answer({ change: { id: 'chg_1' } }, 201));
    const onimported = vi.fn();
    const el = mountUi(OtioImport, { projectId: 'p1', onimported });

    choose(el, '{"OTIO_SCHEMA":"Timeline.1"}');
    await vi.waitFor(() => expect(onimported).toHaveBeenCalled());

    const [url, init] = fetchMock.mock.calls[0]!;
    expect(String(url)).toBe(`${location.origin}/engine/api/projects/p1/import/otio`);
    // No `autoApprove`: the editor sees it before it replaces the cut.
    expect(JSON.parse(String(init?.body))).toEqual({ otio: { OTIO_SCHEMA: 'Timeline.1' } });
    expect(el.textContent).toContain('Needs review');
  });

  it('lists the footage the engine says is missing, as text', async () => {
    fetchMock.mockResolvedValue(
      answer(
        {
          error: {
            code: 'otio_import',
            message: 'Some footage is not in this project.',
            details: { missing: ['<b>beach.mp4</b>'] },
          },
        },
        400
      )
    );
    const el = mountUi(OtioImport, { projectId: 'p1' });

    choose(el, '{}');
    await vi.waitFor(() =>
      expect(el.querySelector('[role="alert"]')?.textContent).toContain('not in this project')
    );

    expect(el.querySelector('li')?.textContent).toBe('<b>beach.mp4</b>');
    expect(el.querySelector('li b')).toBeNull();
  });

  it('refuses a file that is not JSON without asking the engine', async () => {
    const el = mountUi(OtioImport, { projectId: 'p1' });

    choose(el, '<xml/>');
    await vi.waitFor(() =>
      expect(el.querySelector('[role="alert"]')?.textContent).toContain('not an OTIO file')
    );

    expect(fetchMock).not.toHaveBeenCalled();
  });
});
