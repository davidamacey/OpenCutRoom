// Stand-in for Scarlet's apps/web/src/lib/client.ts, so the files copied beside this one stay byte for byte: the
// engine client they call `api`, and fetch with the body reader they expect.
export { engine as api } from '#lib/engine/client.js';
export { sessionFetch as loggedFetch } from '#lib/api/http.js';

/** Scarlet times the body read for its app log; cutroom keeps no page log. */
export function readLoggedBody<T>(_response: Response, read: () => Promise<T>): Promise<T> {
  return read();
}
