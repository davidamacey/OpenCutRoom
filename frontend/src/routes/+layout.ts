// A single-page app: every page needs the browser (video, MediaSource, storage).
// https://svelte.dev/docs/kit/single-page-apps
import { redirect } from '@sveltejs/kit';
import { authSession, type AuthSession } from '#lib/api/http.js';
import { loginPath } from '#lib/api/redirect.js';
import type { LayoutLoad } from './$types';

export const ssr = false;

/**
 * Asks once, before any page asks for its data, whether this browser is signed in. Without this a signed-out address
 * fired every request the page makes, each answered 401.
 */
export const load: LayoutLoad = async ({ url, untrack }) => {
  // Untracked: moving between pages must not ask again. Signing in or out reloads the app.
  const { path, here } = untrack(() => ({ path: url.pathname, here: url.pathname + url.search }));
  let session: AuthSession | null = null;
  if (path !== '/login') {
    // A server that does not answer is left to the page, which says so.
    session = await authSession().catch(() => null);
    if (session && !session.signed_in) redirect(307, loginPath(here));
  }
  return { session };
};
