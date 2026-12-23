// The server's media folders (`GET /api/files`), so footage is imported where it lies.
import { apiGet } from '#lib/api/http.js';

export interface FileEntry {
  name: string;
  /** As the engine reads it. */
  path: string;
  kind: 'dir' | 'file';
  size?: number;
}

export interface FilePage {
  items: FileEntry[];
  next_cursor: string | null;
}

/** One page of a folder; no folder means the media roots. */
export function listFiles(dir: string, cursor?: string): Promise<FilePage> {
  const query = new URLSearchParams({ limit: '200' });
  if (dir) query.set('dir', dir);
  if (cursor) query.set('cursor', cursor);
  return apiGet<FilePage>(`/files?${query}`);
}
