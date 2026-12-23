// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ScarletApiError } from '@scarlet/shared';
import { engine } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { MediaLibrary } from './library.svelte.js';

vi.mock('#lib/engine/client.js', () => ({
  engine: { importMedia: vi.fn(), importLocalMedia: vi.fn(), uploadMedia: vi.fn() },
  engineError: (e: unknown) => (e as Error).message,
}));

const api = vi.mocked(engine, true);
const asset = (id: string) => ({ media: { id, kind: 'video' as const, name: id, path: id } });

beforeEach(() => {
  vi.clearAllMocks();
  toast.items = [];
});

describe('MediaLibrary', () => {
  it('imports from the approved folder when the engine refuses a plain path', async () => {
    api.importMedia.mockRejectedValue(new ScarletApiError(403, 'forbidden', 'Use media_import'));
    api.importLocalMedia.mockResolvedValue(asset('a'));
    const library = new MediaLibrary('project');
    await library.importPath('/media/a.mp4', 'a.mp4');
    expect(api.importLocalMedia).toHaveBeenCalledWith('project', '/media/a.mp4', expect.anything());
    expect(library.items.map((m) => m.id)).toEqual(['a']);
    expect(library.pending).toEqual([]);
  });

  it('reports any other refusal and clears the pending row', async () => {
    api.importMedia.mockRejectedValue(new ScarletApiError(400, 'unreadable_media', 'Not media.'));
    const library = new MediaLibrary('project');
    await library.importPath('/media/a.txt', 'a.txt');
    expect(api.importLocalMedia).not.toHaveBeenCalled();
    expect(toast.items.map((t) => t.text)).toEqual(['a.txt: Not media.']);
    expect(library.pending).toEqual([]);
  });

  it("follows the engine's media events for its own project only", () => {
    const library = new MediaLibrary('project');
    library.apply({ type: 'media.updated', projectId: 'other', media: asset('x').media });
    library.apply({ type: 'media.updated', projectId: 'project', media: asset('a').media });
    expect(library.items.map((m) => m.id)).toEqual(['a']);
    library.apply({ type: 'media.removed', projectId: 'project', mediaId: 'a' });
    expect(library.items).toEqual([]);
  });

  it('keeps a newer state from the events over the older one an upload answers with', async () => {
    const library = new MediaLibrary('project');
    const ingesting = { ...asset('a').media, status: 'ingesting' as const };
    api.uploadMedia.mockImplementation(async () => {
      // The engine finishes the file and says so before it answers the upload.
      library.apply({ type: 'media.updated', projectId: 'project', media: asset('a').media });
      return { media: ingesting };
    });
    await library.upload([new File(['x'], 'a.mp4')]);
    expect(library.items).toEqual([asset('a').media]);
  });
});
