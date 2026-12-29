// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import MediaDetailsDialog from './MediaDetailsDialog.svelte';

describe('MediaDetailsDialog', () => {
  // jsdom has no showModal.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false;
  };

  const props = () => ({
    asset: { id: 'a', kind: 'video', name: 'a.mp4', path: 'a' },
    facts: {
      media_id: 'a',
      name: 'a.mp4',
      kind: 'video',
      rating: 2,
      keywords: ['sea'],
      caption: '<img src=x onerror=alert(1)>',
      people: [{ name: '<b>Ada</b>', confirmed: true }],
      objects: [],
      favourite: false,
      analysis: { source: 'library' },
    },
    folders: [],
    onclose: vi.fn(),
    onmove: vi.fn(),
    onsetaside: vi.fn(),
    onmark: vi.fn(),
  });

  it('shows captions and names as text, never as markup', () => {
    const el = mountUi(MediaDetailsDialog, props());
    expect(el.textContent).toContain('<img src=x onerror=alert(1)>');
    expect(el.textContent).toContain('<b>Ada</b>');
    expect(el.querySelector('img, b')).toBeNull();
  });

  it('saves the rating and the keywords together', () => {
    const given = props();
    const el = mountUi(MediaDetailsDialog, given);
    const rating = el.querySelector<HTMLSelectElement>('select[name="rating"]')!;
    rating.value = '5';
    rating.dispatchEvent(new Event('change', { bubbles: true }));
    const keywords = el.querySelector<HTMLInputElement>('input[name="keywords"]')!;
    expect(keywords.value).toBe('sea');
    keywords.value = 'sea, sand ,';
    keywords.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    el.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    expect(given.onmark).toHaveBeenCalledWith({ rating: 5, keywords: ['sea', 'sand'] });
  });

  it('shows the line kept with the file, so a credit can be copied after it was added', () => {
    const given = props();
    const facts = 'Licence: CC-BY-4.0. Credit on the closing card: <b>Rain</b> by Ann';
    const el = mountUi(MediaDetailsDialog, { ...given, asset: { ...given.asset, facts } });
    expect(el.textContent).toContain(facts);
    expect(el.querySelector('b')).toBeNull();
  });

  it('marks a 360° video', () => {
    const given = props();
    expect(mountUi(MediaDetailsDialog, given).textContent).not.toContain('360°');
    const asset = { ...given.asset, projection: 'equirectangular' };
    expect(mountUi(MediaDetailsDialog, { ...given, asset }).textContent).toContain('360°');
  });
});
