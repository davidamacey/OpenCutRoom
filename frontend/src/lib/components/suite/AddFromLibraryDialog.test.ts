// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import AddFromLibraryDialog from './AddFromLibraryDialog.svelte';

afterEach(() => vi.unstubAllGlobals());

const button = (el: HTMLElement, text: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.includes(text));

describe('AddFromLibraryDialog', () => {
  // jsdom has no showModal.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false;
  };

  it('pulls what is picked into the open project and makes no project', async () => {
    const job = { id: 'j1', state: 'queued' };
    const pages: Record<string, unknown> = {
      '/api/op/projects': { items: [{ id: 'family', name: 'Family', image_count: 1 }] },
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
            alt: '<img src=x onerror=alert(1)>',
            moment: null,
          },
        ],
        next_cursor: null,
      },
      '/api/projects/p1/pull': { job },
    };
    const sent: { method: string; path: string; body: unknown }[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init: RequestInit) => {
        const address = new URL(url);
        const path = `${address.pathname}${address.search}`;
        sent.push({
          method: init.method ?? 'GET',
          path,
          body: init.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify(pages[path]), { status: 200 });
      })
    );
    const onclose = vi.fn();
    const onqueued = vi.fn();
    const el = mountUi(AddFromLibraryDialog, { projectId: 'p1', onclose, onqueued });
    await vi.waitFor(() => expect(button(el, 'Portugal')).toBeDefined());
    expect(button(el, 'Add to project')!.disabled).toBe(true);
    button(el, 'Portugal')!.click();
    const tile = () => el.querySelector<HTMLButtonElement>('li button[aria-pressed]');
    await vi.waitFor(() => expect(tile()).not.toBeNull());
    // A caption is text, never markup.
    expect(el.querySelector('img[onerror]')).toBeNull();
    tile()!.click();
    flushSync();
    button(el, 'Add to project')!.click();

    await vi.waitFor(() => expect(onqueued).toHaveBeenCalledWith(job));
    expect(onclose).toHaveBeenCalled();
    expect(sent.filter((r) => r.method !== 'GET')).toEqual([
      {
        method: 'POST',
        path: '/api/projects/p1/pull',
        body: { op_project: 'family', item_ids: ['ab'] },
      },
    ]);
  });
});
