// The one module that knows where the server is (plan §4.3). The web build and the desktop build both load the page
// from cutroom itself, so every address is same-origin; the desktop app differs only in how the session is started
// (a one-time token in the first URL instead of the login page).
export const ORIGIN = window.location.origin;
/** Scarlet's engine, behind cutroom's proxy, which adds the engine token. */
export const ENGINE_BASE = `${ORIGIN}/engine`;
/** cutroom's own API. */
export const API_BASE = `${ORIGIN}/api`;
