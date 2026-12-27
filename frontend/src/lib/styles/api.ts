// The one engine route the Styles page needs that the client has no call for.
import { sessionFetch } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';

export async function clearProjectStyle(projectId: string): Promise<void> {
  const response = await sessionFetch(
    `${ENGINE_BASE}/api/projects/${encodeURIComponent(projectId)}/style-guide`,
    { method: 'DELETE', signal: AbortSignal.timeout(30_000) }
  );
  if (!response.ok) {
    throw new Error(`The style was not removed (${response.status}).`);
  }
  // Left unread, a reload right after counts the request as aborted.
  await response.arrayBuffer();
}
