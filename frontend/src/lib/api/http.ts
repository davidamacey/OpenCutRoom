// Requests to cutroom: the session cookie travels by itself (same origin), and an expired session goes to the login page.
import { API_BASE, ORIGIN } from '#lib/api/transport.js';
import { loginPath } from '#lib/api/redirect.js';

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

export function toLogin(): void {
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

/** GET a JSON body from cutroom's `/api`. */
export async function apiGet<T>(path: string): Promise<T> {
  const response = await sessionFetch(`${API_BASE}${path}`, {
    signal: AbortSignal.timeout(API_TIMEOUT_MS),
  });
  if (!response.ok) throw await failure(response);
  return (await response.json()) as T;
}

/** Start a session. A wrong password is an `ApiError` with status 401, not a redirect. */
export async function login(password: string): Promise<void> {
  const response = await fetch(`${ORIGIN}/auth/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ password }),
    signal: AbortSignal.timeout(LOGIN_TIMEOUT_MS),
  });
  if (!response.ok) throw await failure(response);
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

/** End this browser's session on the server, then show the login page. */
export async function logout(): Promise<void> {
  const response = await fetch(`${ORIGIN}/auth/logout`, {
    method: 'POST',
    signal: AbortSignal.timeout(LOGIN_TIMEOUT_MS),
  });
  if (!response.ok) throw await failure(response);
  window.location.assign('/login');
}
