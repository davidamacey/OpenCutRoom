// Keys for the Open WebUI tool server (`/tools`), made and revoked on the settings page. A key's text is shown once.
import { apiGet, apiPost, apiRequest } from '#lib/api/http.js';
import type { NewToolKey, Scope, ToolKey, ToolKeyPage } from '#lib/api/generated/types.gen.js';

export type { NewToolKey, Scope, ToolKey };

/** Most pages of keys read for the list. */
const MAX_PAGES = 5;

export const SCOPES: { value: Scope; label: string; hint: string }[] = [
  { value: 'read', label: 'Look', hint: 'Projects, status, exports and links.' },
  {
    value: 'read+run',
    label: 'Look and run',
    hint: 'Also start an edit request or a film export.',
  },
];

export async function listToolKeys(): Promise<ToolKey[]> {
  const keys: ToolKey[] = [];
  let cursor: string | null | undefined = null;
  for (let page = 0; page < MAX_PAGES; page += 1) {
    const query = new URLSearchParams({ limit: '200' });
    if (cursor) query.set('cursor', cursor);
    const answer: ToolKeyPage = await apiGet<ToolKeyPage>(`/tools/keys?${query}`);
    keys.push(...answer.items);
    cursor = answer.next_cursor;
    if (!cursor) break;
  }
  return keys;
}

export const createToolKey = (name: string, scope: Scope) =>
  apiPost<NewToolKey>('/tools/keys', { name: name.trim(), scope });

export const revokeToolKey = (id: string) =>
  apiRequest<void>('DELETE', `/tools/keys/${encodeURIComponent(id)}`);

/** The tool server's address for Open WebUI's settings (same origin as this page). */
export const toolServerUrl = (origin: string) => `${origin}/tools`;
