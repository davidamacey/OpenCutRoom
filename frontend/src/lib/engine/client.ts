// The engine client for the whole app (contract file: lanes import it, the player-review lane owns it).
// The browser holds no engine token: cutroom's /engine proxy adds it (plan §4; contracts/scarlet.md §0.4).
import { ScarletClient } from '@scarlet/shared';
import { sessionFetch } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';

export const engine = new ScarletClient({
  baseUrl: ENGINE_BASE,
  previewFrames: true,
  fetch: sessionFetch,
});

export { engineError } from './errors.js';
