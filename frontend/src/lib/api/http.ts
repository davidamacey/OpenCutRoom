// Requests to cutroom: the session cookie travels by itself (same origin), and an expired session goes to the login page.
import { API_BASE, ORIGIN } from '#lib/api/transport.js';
import { loginPath } from '#lib/api/redirect.js';
import type { LogoutView } from '#lib/api/generated/index.js';

const LOGIN_TIMEOUT_MS = 15_000;
const API_TIMEOUT_MS = 30_000;

/** cutroom's error body is `{"error":{"code","message"}}`. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/** A sign-out is under way or done: `logout` says where the page goes, and nothing else may take it away. */
let signingOut = false;

/** Leaves for the login page, to come back here afterwards. */
export function toLogin(): void {
  if (signingOut) return;
  if (window.location.pathname === '/login') return;
  window.location.assign(loginPath(window.location.pathname + window.location.search));
}

/** `fetch` for both `/api` and `/engine`. Long reads (renders, uploads) keep the caller's own signal. */
export const sessionFetch: typeof fetch = async (input, init) => {
  const response = await fetch(input, init);
  if (response.status === 401) toLogin();
  return response;
};

async function failure(response: Response): Promise<ApiError> {
  const body = (await response.json().catch(() => null)) as {
    error?: { code?: string; message?: string };
  } | null;
  return new ApiError(
    response.status,
    body?.error?.code ?? 'request_failed',
    body?.error?.message ?? `The server answered ${response.status}.`
  );
}

export type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

export interface RequestOptions {
  /** Defaults to 30 seconds. */
  timeoutMs?: number;
  /** The caller's own signal (a closed dialog), on top of the timeout. */
  signal?: AbortSignal;
}

/**
 * The one request to cutroom's `/api`: a JSON body out, a JSON body back (or nothing on 204), and cutroom's error
 * body as an `ApiError`. A lost connection is an `ApiError` with status 0.
 */
export async function apiRequest<T>(
  method: Method,
  path: string,
  body?: unknown,
  { timeoutMs = API_TIMEOUT_MS, signal }: RequestOptions = {}
): Promise<T> {
  const timeout = AbortSignal.timeout(timeoutMs);
  let response: Response;
  try {
    response = await sessionFetch(`${API_BASE}${path}`, {
      method,
      headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: signal ? AbortSignal.any([timeout, signal]) : timeout,
    });
  } catch (e) {
    if (signal?.aborted) throw e;
    throw new ApiError(0, 'unreachable', 'The server did not answer.');
  }
  if (!response.ok) throw await failure(response);
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

/** GET a JSON body from cutroom's `/api`. */
export const apiGet = <T>(path: string, options?: RequestOptions) =>
  apiRequest<T>('GET', path, undefined, options);

/** POST to cutroom's `/api`, with a JSON body when there is one. */
export const apiPost = <T>(path: string, body?: unknown, options?: RequestOptions) =>
  apiRequest<T>('POST', path, body, options);

/** A failure as a sentence for the page. */
export const errorMessage = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Start a session. A wrong password is an `ApiError` with status 401, not a redirect. The caller leaves the page next,
 * so the answer is read to its end first, even an empty one: a page that goes earlier aborts the request.
 */
export async function login(password: string): Promise<void> {
  const response = await fetch(`${ORIGIN}/auth/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ password }),
    signal: AbortSignal.timeout(LOGIN_TIMEOUT_MS),
  });
  if (!response.ok) throw await failure(response);
  await response.text();
}

/** `GET /auth/session`: whether this browser is signed in, and how this server is signed in to. */
export interface AuthSession {
  signed_in: boolean;
  mode: 'password' | 'desktop';
}

export async function authSession(): Promise<AuthSession> {
  const response = await fetch(`${ORIGIN}/auth/session`, {
    signal: AbortSignal.timeout(LOGIN_TIMEOUT_MS),
  });
  if (!response.ok) throw await failure(response);
  return (await response.json()) as AuthSession;
}

/**
 * End this browser's session on the server, then go where its answer says: the home gate's sign-out, when it names one,
 * else the login page. The session ends before the answer arrives, so the page's other requests may be refused
 * meanwhile; those do not leave for the login page, which would drop the answer.
 */
export async function logout(): Promise<void> {
  signingOut = true;
  try {
    const response = await fetch(`${ORIGIN}/auth/logout`, {
      method: 'POST',
      signal: AbortSignal.timeout(LOGIN_TIMEOUT_MS),
    });
    if (!response.ok) throw await failure(response);
    const body = await response.text();
    // Back can show this page again as it was left: signed in to look at, and still signing out.
    window.addEventListener('pageshow', (event) => {
      if (event.persisted) window.location.reload();
    });
    window.location.assign(
      response.status === 200 ? (JSON.parse(body) as LogoutView).redirect : '/login'
    );
  } catch (e) {
    signingOut = false;
    throw e;
  }
}
