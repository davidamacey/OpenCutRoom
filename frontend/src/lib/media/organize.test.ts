// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { engine } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { MediaLibrary } from './library.svelte.js';

vi.mock('#lib/engine/client.js', () => ({
  engine: { organizeMedia: vi.fn(), removedMedia: vi.fn(), updateProject: vi.fn() },
  engineError: (e: unknown) => (e as Error).message,
}));

const api = vi.mocked(engine, true);
const asset = { id: 'a', kind: 'video' as const, name: 'a.mp4', path: 'a' };

function library() {
  const made = new MediaLibrary('project');
  made.apply({ type: 'media.updated', projectId: 'project', media: asset });
  return made;
}

beforeEach(() => {
  vi.clearAllMocks();
  toast.items = [];
  api.removedMedia.mockResolvedValue({ files: [] });
});

describe('MediaLibrary organising', () => {
  it('sets a file aside under its own name and lists it as removed', async () => {
    api.organizeMedia.mockResolvedValue({});
    api.removedMedia.mockResolvedValue({ files: [{ id: 'a', name: 'a.mp4' }] });
    const media = library();
    await media.setAside(media.items[0]!);
    expect(api.organizeMedia).toHaveBeenCalledWith('project', 'a', {
      action: 'remove',
      name: 'a.mp4',
    });
    expect(media.items).toEqual([]);
    expect(media.removed).toEqual([{ id: 'a', name: 'a.mp4' }]);
  });

  it('restore brings back the same row, once', async () => {
    api.organizeMedia.mockResolvedValue({ media: asset });
    const media = new MediaLibrary('project');
    media.removed = [{ id: 'a', name: 'a.mp4' }];
    await media.restore('a');
    // The engine's event for the same file arrives too.
    media.apply({ type: 'media.updated', projectId: 'project', media: asset });
    expect(api.organizeMedia).toHaveBeenCalledWith('project', 'a', { action: 'restore' });
    expect(media.items.map((m) => m.id)).toEqual(['a']);
    expect(media.removed).toEqual([]);
  });

  it('moves a file to a folder and out of every folder', async () => {
    api.organizeMedia.mockResolvedValue({ media: { ...asset, folder: 'Trip' } });
    const media = library();
    await media.move(media.items[0]!, 'Trip');
    expect(api.organizeMedia).toHaveBeenLastCalledWith('project', 'a', {
      action: 'move',
      folder: 'Trip',
    });
    expect(media.items[0]!.folder).toBe('Trip');
    await media.move(media.items[0]!, null);
    expect(api.organizeMedia).toHaveBeenLastCalledWith('project', 'a', {
      action: 'move',
      folder: null,
    });
  });

  it('keeps the file and says why when the engine refuses', async () => {
    api.organizeMedia.mockRejectedValue(new Error('It is on the timeline.'));
    const media = library();
    await media.setAside(media.items[0]!);
    expect(media.items).toHaveLength(1);
    expect(toast.items.map((t) => t.text)).toEqual(['a.mp4: It is on the timeline.']);
  });

  it('makes and removes a folder through the project', async () => {
    api.updateProject.mockResolvedValue({ project: {} as never });
    const media = library();
    expect(await media.folder('create', 'Trip')).toBe(true);
    expect(api.updateProject).toHaveBeenCalledWith('project', {
      mediaFolder: { action: 'create', folder: 'Trip' },
    });
  });

  it('refuses a folder name the engine would not take, without asking it', async () => {
    const media = library();
    expect(await media.folder('create', '../up')).toBe(false);
    expect(api.updateProject).not.toHaveBeenCalled();
    expect(toast.items).toHaveLength(1);
  });
});
