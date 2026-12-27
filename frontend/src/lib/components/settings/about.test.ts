// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import AboutCard from './AboutCard.svelte';
import SourceNotice from './SourceNotice.svelte';
import { AI_MODELS } from './aiModels.js';
import { loadLicences, readLicence, thirdParty } from './about.js';

const index = {
  source: 'https://github.com/davidamacey/OpenCutRoom',
  files: ['LICENSE', 'NOTICE', 'npm-page.txt', 'rust-crates.txt', 'scarlet-runtime/whisper.txt'],
};

function serve(files: Record<string, string | number>) {
  const fetched = vi.fn(async (url: string) => {
    const body = files[url];
    if (typeof body === 'number') return new Response('', { status: body });
    if (body === undefined) return new Response('', { status: 404 });
    return new Response(body);
  });
  vi.stubGlobal('fetch', fetched);
  return fetched;
}

// jsdom has no showModal.
HTMLDialogElement.prototype.showModal ??= function () {};
HTMLDialogElement.prototype.close ??= function () {};

afterEach(() => vi.unstubAllGlobals());

describe('about', () => {
  it('reads the build list of licence files and where the source is', async () => {
    serve({ '/licenses/index.json': JSON.stringify(index) });
    await expect(loadLicences()).resolves.toEqual(index);
  });

  it('refuses a list that is not one, or a source that is not an https address', async () => {
    serve({ '/licenses/index.json': JSON.stringify({ files: 'LICENSE' }) });
    await expect(loadLicences()).rejects.toThrow(/licence list/);
    serve({ '/licenses/index.json': JSON.stringify({ ...index, source: 'javascript:alert(1)' }) });
    await expect(loadLicences()).rejects.toThrow(/licence list/);
    serve({ '/licenses/index.json': 404 });
    await expect(loadLicences()).rejects.toThrow(/no licence files/);
  });

  it('reads one file as text, and only a file from the list', async () => {
    serve({ '/licenses/NOTICE': 'Scarlet <MIT>' });
    await expect(readLicence(index, 'NOTICE')).resolves.toBe('Scarlet <MIT>');
    await expect(readLicence(index, '../openapi.json')).rejects.toThrow(/not a licence file/);
  });

  it('lists the third-party files apart from the licence and NOTICE', () => {
    expect(thirdParty(index)).toEqual([
      'npm-page.txt',
      'rust-crates.txt',
      'scarlet-runtime/whisper.txt',
    ]);
  });
});

describe('AboutCard', () => {
  it('names the version and licence, links the source, and shows a file as text', async () => {
    serve({
      '/licenses/index.json': JSON.stringify(index),
      '/licenses/LICENSE': 'GNU AFFERO GENERAL PUBLIC LICENSE',
    });
    const el = mountUi(AboutCard, { version: '0.0.1' });
    await vi.waitFor(() => expect(el.textContent).toContain('rust-crates.txt'));
    expect(el.textContent).toContain('Version 0.0.1');
    expect(el.textContent).toContain('GNU Affero General Public License v3 or later');
    const source = el.querySelector<HTMLAnchorElement>(
      'a[href="https://github.com/davidamacey/OpenCutRoom"]'
    );
    expect(source?.textContent).toContain('Source code');
    expect(source?.rel).toContain('noopener');

    const view = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Read the licence')
    )!;
    view.click();
    await vi.waitFor(() =>
      expect(document.querySelector('dialog pre')?.textContent).toBe(
        'GNU AFFERO GENERAL PUBLIC LICENSE'
      )
    );
  });

  it('credits Scarlet and Desert Ant Labs with links, even without licence files', async () => {
    serve({ '/licenses/index.json': 404 });
    const el = mountUi(AboutCard, { version: undefined });
    const ant = el.querySelector<HTMLAnchorElement>('a[href="https://desertant.com"]');
    expect(ant?.textContent).toContain('Powered by Desert Ant Labs');
    expect(ant?.rel).toContain('noopener');
    expect(el.textContent).toContain('Uhm');
    expect(el.querySelector('a[href="https://github.com/Forward-Future/scarlet"]')).not.toBeNull();
  });

  it('says so when the build carries no licence files', async () => {
    serve({ '/licenses/index.json': 404 });
    const el = mountUi(AboutCard, { version: undefined });
    await vi.waitFor(() => expect(el.textContent).toContain('no licence files'));
  });
});

describe('the AI models in About', () => {
  it('names each model with its licence, a link and the credit its publisher asks for', () => {
    serve({ '/licenses/index.json': 404 });
    const el = mountUi(AboutCard, { version: undefined });
    const row = (name: string) =>
      [...el.querySelectorAll('li')].find((li) => li.textContent?.includes(name));
    expect(row('Kokoro')?.textContent).toContain('Open source');
    // Published weights are not always open source.
    for (const name of ['LTX-2.5', 'FLUX.3', 'FLUX.2 dev', 'SAM Audio', 'F5-TTS', 'InsightFace']) {
      expect(row(name)?.textContent, name).toContain('Not open source');
    }
    expect(row('Fish Audio S2 Pro')?.textContent).toContain('Built with Fish Audio');
    expect(row('Parakeet')?.textContent).toContain('NVIDIA');
    expect(row('pyannote')?.textContent).toContain('CC-BY-4.0');
    expect(el.querySelector('#ai-model-licences')).not.toBeNull();
  });

  it('links every licence over https', () => {
    for (const model of AI_MODELS.flatMap((group) => group.models)) {
      expect(model.href, model.name).toMatch(/^https:\/\//);
      if (model.terms === 'credit') expect(model.credit, model.name).toBeTruthy();
    }
  });
});

describe('SourceNotice', () => {
  it('offers the source and the licence before sign-in', async () => {
    serve({ '/licenses/index.json': JSON.stringify(index) });
    const el = mountUi(SourceNotice, {});
    await vi.waitFor(() =>
      expect(
        el.querySelector('a[href="https://github.com/davidamacey/OpenCutRoom"]')
      ).not.toBeNull()
    );
    expect(el.querySelector('a[href="/licenses/LICENSE"]')).not.toBeNull();
  });
});
