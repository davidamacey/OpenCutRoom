// Where the login page sends people, kept apart from the pages so it can be tested.

/** The login address that comes back to `current` (path and query) afterwards. */
export function loginPath(current: string): string {
  const next = safeNext(current);
  return next === '/' ? '/login' : `/login?next=${encodeURIComponent(next)}`;
}

/**
 * Only a page on this server may follow a login: never another site, and never the login page again. The address is
 * parsed as the browser will parse it (it drops tabs and newlines and reads `\` as `/`) and judged by its origin, not
 * by how the text looks.
 * https://cheatsheetseries.owasp.org/cheatsheets/Unvalidated_Redirects_and_Forwards_Cheat_Sheet.html
 */
export function safeNext(next: string | null): string {
  if (!next?.startsWith('/')) return '/';
  const url = onThisServer(next);
  if (!url || url.pathname === '/login') return '/';
  const path = url.pathname + url.search + url.hash;
  // `/.//host` parses as a path here, but rebuilds to `//host`: what will be used is parsed again.
  return onThisServer(path) ? path : '/';
}

function onThisServer(address: string): URL | null {
  const { origin } = window.location;
  try {
    const url = new URL(address, origin);
    return url.origin === origin ? url : null;
  } catch {
    return null;
  }
}
