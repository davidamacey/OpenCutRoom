// Where the login page sends people, kept apart from `window` so it can be tested.

/** The login address that comes back to `current` (path and query) afterwards. */
export function loginPath(current: string): string {
  const next = safeNext(current);
  return next === '/' ? '/login' : `/login?next=${encodeURIComponent(next)}`;
}

/** Only a path on this server may follow a login: never another site, and never the login page again. */
export function safeNext(next: string | null): string {
  if (!next || !next.startsWith('/') || next.startsWith('//') || next.includes('\\')) return '/';
  return next === '/login' || next.startsWith('/login?') ? '/' : next;
}
