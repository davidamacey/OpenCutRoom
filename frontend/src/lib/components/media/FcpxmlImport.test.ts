// @vitest-environment jsdom
import { createProject, emptyTimeline } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import FcpxmlImport from './FcpxmlImport.svelte';

const project = {
  ...createProject('Trip', { fps: 25 }),
  media: [{ id: 'beach', kind: 'video', name: 'beach.mov', path: '/m/beach.mov', duration: 9 }],
};
const timeline = { ...emptyTimeline('p1'), version: 'v_now' };
const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  vi.stubGlobal('fetch', fetchMock);
  fetchMock.mockImplementation((input, init) => {
    const body =
      init?.method === 'POST'
        ? { change: { id: 'chg_1' } }
        : String(input).includes('/timeline')
          ? { timeline }
          : { project };
    return Promise.resolve(new Response(JSON.stringify(body), { status: 200 }));
  });
});
afterEach(() => {
  fetchMock.mockReset();
  vi.unstubAllGlobals();
});

const xml = (name: string, inside = '') => `<!DOCTYPE fcpxml><fcpxml version="1.11"><resources>
  <asset id="r2" hasVideo="1"><media-rep src="file:///x/${name}"/></asset></resources>
  <project><sequence format="r1"><spine>
    <asset-clip ref="r2" offset="0s" duration="4s">${inside}</asset-clip>
  </spine></sequence></project></fcpxml>`;

function choose(el: HTMLElement, text: string) {
  const input = el.querySelector<HTMLInputElement>('input[type="file"]')!;
  Object.defineProperty(input, 'files', {
    configurable: true,
    value: [new File([text], 'cut.fcpxml')],
  });
  input.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
}
const posts = () => fetchMock.mock.calls.filter(([, init]) => init?.method === 'POST');

describe('FcpxmlImport', () => {
  it('sends the cut as a proposal against the open version, never approved', async () => {
    const onimported = vi.fn();
    const el = mountUi(FcpxmlImport, { projectId: 'p1', onimported });

    choose(el, xml('beach.mov'));
    await vi.waitFor(() => expect(onimported).toHaveBeenCalled());

    const [url, init] = posts()[0]!;
    expect(String(url)).toContain('/engine/api/projects/p1/changes');
    const body = JSON.parse(String(init?.body));
    expect(Object.keys(body).sort()).toEqual(['description', 'fromVersion', 'timeline']);
    expect(body.fromVersion).toBe('v_now');
    expect(body.timeline.tracks[0].clips).toMatchObject([{ mediaId: 'beach', sourceOut: 4 }]);
    expect(el.textContent).toContain('Needs review');
  });

  it('stays open to say what was left out, as text', async () => {
    const onimported = vi.fn();
    const el = mountUi(FcpxmlImport, { projectId: 'p1', onimported });

    choose(el, xml('beach.mov', '<filter-video name="&lt;b&gt;Glow&lt;/b&gt;"/>'));
    await vi.waitFor(() => expect(el.querySelector('li')).not.toBeNull());

    expect(el.querySelector('li')?.textContent).toBe('Effects: <b>Glow</b>');
    expect(onimported).not.toHaveBeenCalled();
  });

  it('lists missing footage and proposes nothing', async () => {
    const el = mountUi(FcpxmlImport, { projectId: 'p1' });

    choose(el, xml('cat.mov'));
    await vi.waitFor(() => expect(el.querySelector('[role="alert"]')).not.toBeNull());

    expect(el.querySelector('li')?.textContent).toBe('cat.mov');
    expect(posts()).toEqual([]);
  });
});
