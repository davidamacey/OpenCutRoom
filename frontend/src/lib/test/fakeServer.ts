/** A stand-in for cutroom and its engine: `fetch` answers from a table, and every request is kept. */
import { vi } from 'vitest';

export interface Sent {
  method: string;
  /** Path and query. */
  path: string;
  body: unknown;
}

/** A body, or a status and a body; a function sees the request, and its count among those of its route. */
export type Answer = unknown | ((sent: Sent, count: number) => unknown);

export const failure = (status: number, code: string, message: string) => ({
  status,
  error: { error: { code, message } },
});

export const job = (id: string, state: string, result?: unknown, error?: string) => ({
  id,
  kind: 'x',
  state,
  progress: state === 'succeeded' ? 1 : 0.5,
  result,
  error,
  created_at: 1,
  updated_at: 1,
});

/** Routes are `"GET /api/x"`; a query is matched only when the route names one. */
export function fakeServer(routes: Record<string, Answer>) {
  const sent: Sent[] = [];
  const counts = new Map<string, number>();
  const fetch = vi.fn(async (input: string | URL, init?: RequestInit) => {
    const url = new URL(String(input), window.location.origin);
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : init?.body;
    const request = { method, path: `${url.pathname}${url.search}`, body };
    sent.push(request);
    const key =
      [`${method} ${request.path}`, `${method} ${url.pathname}`].find((k) => k in routes) ?? '';
    if (!key)
      return new Response(JSON.stringify({ error: { code: 'none', message: request.path } }), {
        status: 404,
      });
    const count = (counts.get(key) ?? 0) + 1;
    counts.set(key, count);
    let answer = routes[key];
    if (typeof answer === 'function') answer = await answer(request, count);
    const failed = answer as { status?: number; error?: unknown } | undefined;
    if (typeof failed?.status === 'number' && failed.error) {
      return new Response(JSON.stringify(failed.error), { status: failed.status });
    }
    return new Response(JSON.stringify(answer ?? {}), { status: 200 });
  });
  vi.stubGlobal('fetch', fetch);
  /** The requests made, as `"POST /path"`, without the reads. */
  const writes = () => sent.filter((s) => s.method !== 'GET').map((s) => `${s.method} ${s.path}`);
  return { sent, writes };
}
