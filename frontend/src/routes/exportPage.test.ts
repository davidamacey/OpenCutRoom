// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import ExportPage from './p/[id]/export/+page.svelte';

vi.mock('$app/state', () => ({
  page: { params: { id: 'p1' }, url: new URL('http://cutroom/p/p1/export?in=2&out=8') },
}));

afterEach(() => vi.unstubAllGlobals());

const workspace = {
  project: {
    id: 'p1',
    name: 'Trip',
    settings: { fps: 30, width: 1920, height: 1080, aspect: '16:9' },
    media: [],
  },
  timeline: timeline([
    track('v1', 'video', [media('a', 0, 0, 20)]),
    track('c1', 'caption', [caption('c', 3, 6, 'Hello')]),
  ]),
};

describe('the export page', () => {
  it('gives the captions the range the video takes, and follows it as it changes', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string | URL) => {
        const address = String(url);
        const body = address.includes('view=workspace')
          ? workspace
          : address.endsWith('/branches')
            ? { branches: [] }
            : address.includes('/api/settings')
              ? {}
              : { renders: [] };
        return new Response(JSON.stringify(body), { status: 200 });
      })
    );
    const el = mountUi(ExportPage as never);
    const srt = () => el.querySelector<HTMLAnchorElement>('a[href*="export.srt"]');
    await vi.waitFor(() => expect(srt()).not.toBeNull());
    expect(srt()!.href).toContain('start=2&end=8');

    const from = [...el.querySelectorAll('label')]
      .find((l) => l.querySelector('.label')?.textContent === 'From')!
      .querySelector('input')!;
    from.value = '0:04.000';
    from.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(srt()!.href).toContain('start=4&end=8');
  });
});
