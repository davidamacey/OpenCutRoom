// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { failure, fakeServer, job } from '#lib/test/fakeServer.js';
import { mountUi } from '#lib/test/mountUi.js';
import SendToLibrary from './SendToLibrary.svelte';

afterEach(() => vi.unstubAllGlobals());

// jsdom has no showModal.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.open = true;
};
HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
  this.open = false;
};

const media = [
  { id: 'm1', name: 'a.mp4' },
  { id: 'm2', name: 'b.jpg' },
];
const settings = (write: boolean) => ({
  openprocessor_url: 'http://op.local',
  openprocessor_write_key_set: write,
});
const report = {
  op_project: 'family',
  items: [
    { media_id: 'm1', state: 'analysed', sent: true, note: null },
    { media_id: 'm2', state: 'refused', sent: false, note: 'It is not a picture.' },
  ],
};

const text = (el: HTMLElement) => el.textContent!.replace(/\s+/g, ' ');
const button = (el: HTMLElement, name: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent!.trim() === name);
const press = async (el: HTMLElement, name: string) => {
  await vi.waitFor(() => expect(button(el, name)?.disabled).toBe(false));
  button(el, name)!.click();
  flushSync();
};

describe('SendToLibrary', () => {
  it('is absent without a write key', async () => {
    const { sent } = fakeServer({ 'GET /api/settings': settings(false) });
    const el = mountUi(SendToLibrary, { projectId: 'p1', media });
    await vi.waitFor(() => expect(sent).toHaveLength(1));
    await new Promise((done) => setTimeout(done, 10));
    expect(el.querySelector('button')).toBeNull();
  });

  it('says what goes where, ticks nothing itself, and one press sends one request', async () => {
    const { sent, writes } = fakeServer({
      'GET /api/settings': settings(true),
      'GET /api/op/projects': { items: [{ id: 'family', name: 'Family', image_count: 2 }] },
      'POST /api/projects/p1/library/send': { job: job('j1', 'queued') },
      'GET /api/jobs/j1': job('j1', 'succeeded', report),
    });
    const el = mountUi(SendToLibrary, { projectId: 'p1', media });
    await press(el, 'Send to the library');
    await vi.waitFor(() =>
      expect(text(el)).toContain('sent to the library Family at http://op.local')
    );
    expect(button(el, 'Send 0 files')!.disabled).toBe(true);
    expect(writes()).toEqual([]);

    el.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    flushSync();
    await press(el, 'Send 1 file');
    button(el, 'Send 1 file')?.click();
    await vi.waitFor(() => expect(text(el)).toContain('b.jpg: It is not a picture.'));
    expect(text(el)).toContain('1 analysed, 1 not sent');
    expect(writes()).toEqual(['POST /api/projects/p1/library/send']);
    expect(sent.find((s) => s.method === 'POST')!.body).toEqual({
      op_project: 'family',
      media_ids: ['m1'],
    });
  });

  it('shows why the send cannot start', async () => {
    fakeServer({
      'GET /api/settings': settings(true),
      'GET /api/op/projects': { items: [{ id: 'family', name: 'Family', image_count: 2 }] },
      'POST /api/projects/p1/library/send': failure(
        409,
        'no_shared_folder',
        'Set the films folder.'
      ),
    });
    const el = mountUi(SendToLibrary, { projectId: 'p1', media });
    await press(el, 'Send to the library');
    await press(el, 'Select all');
    await press(el, 'Send 2 files');
    await vi.waitFor(() => expect(text(el)).toContain('Set the films folder.'));
  });
});
