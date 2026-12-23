// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import FromAlbumDialog from './FromAlbumDialog.svelte';

afterEach(() => vi.unstubAllGlobals());

function answer(status: number, body: unknown) {
  return new Response(JSON.stringify(body), { status });
}

const button = (el: HTMLElement, text: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.includes(text));

describe('FromAlbumDialog', () => {
  // jsdom has no showModal.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false;
  };

  it('renders nothing while closed', () => {
    const el = mountUi(FromAlbumDialog, { open: false, onclose: vi.fn(), oncreated: vi.fn() });
    expect(el.querySelector('dialog')).toBeNull();
  });

  it('points to Settings when OpenProcessor is not set up', async () => {
    const error = { code: 'op_not_configured', message: 'OpenProcessor is not set up.' };
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => answer(409, { error }))
    );
    const el = mountUi(FromAlbumDialog, { open: true, onclose: vi.fn(), oncreated: vi.fn() });
    await vi.waitFor(() => expect(el.querySelector('a[href="/settings"]')).not.toBeNull());
  });

  it('lists albums and counts what is picked from one', async () => {
    const pages: Record<string, unknown> = {
      '/api/op/projects': { items: [{ id: 'family', name: 'Family', image_count: 2 }] },
      '/api/op/projects/family/albums': {
        items: [{ album_id: 'al1', title: 'Portugal', count: 1, cover_image_id: null }],
        next_cursor: null,
      },
      '/api/op/projects/family/items?album=al1': {
        items: [
          {
            image_id: 'ab',
            kind: 'photo',
            taken_local: null,
            duration_s: null,
            alt: 'Tram',
            moment: null,
          },
        ],
        next_cursor: null,
      },
    };
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        const address = new URL(url);
        return answer(200, pages[`${address.pathname}${address.search}`]);
      })
    );
    const el = mountUi(FromAlbumDialog, { open: true, onclose: vi.fn(), oncreated: vi.fn() });
    await vi.waitFor(() => expect(button(el, 'Portugal')).toBeDefined());
    expect(button(el, 'Create project')!.disabled).toBe(true);

    button(el, 'Portugal')!.click();
    await vi.waitFor(() => expect(el.querySelector('[aria-label="Tram"]')).not.toBeNull());
    el.querySelector<HTMLButtonElement>('[aria-label="Tram"]')!.click();
    flushSync();

    expect(el.textContent).toContain('1 item picked');
    expect(button(el, 'Create project')!.disabled).toBe(false);
    expect(el.querySelector<HTMLInputElement>('input.input')!.placeholder).toBe('Portugal');
  });
});
