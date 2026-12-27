// The finished mix's loudness (EBU R128), which the engine measures on the soundtrack an export would carry.
import { sessionFetch } from '#lib/api/http.js';
import { engine } from '#lib/engine/client.js';

export interface Loudness {
  /** Null for silence, or a cut too short to measure. */
  lufs: number | null;
  truePeak: number | null;
}

/** Each ask waits this long at the engine for the sound to render, so asking again needs no pause here. */
const WAIT_S = 20;
const MOST_ASKS = 15;
const TIMEOUT_MS = (WAIT_S + 10) * 1000;

interface Answer {
  state?: 'ready' | 'preparing';
  integratedLufs?: number | null;
  truePeakDbtp?: number | null;
  error?: { message?: string };
}

export async function mixLoudness(
  projectId: string,
  version: string,
  send: typeof fetch = sessionFetch,
  signal?: AbortSignal
): Promise<Loudness> {
  const url = `${engine.fileUrl(`/projects/${encodeURIComponent(projectId)}/mix-loudness`)}?wait=${WAIT_S}`;
  for (let ask = 0; ask < MOST_ASKS; ask++) {
    const timeout = AbortSignal.timeout(TIMEOUT_MS);
    const response = await send(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ version }),
      signal: signal ? AbortSignal.any([signal, timeout]) : timeout,
    });
    const answer = (await response.json().catch(() => ({}))) as Answer;
    if (!response.ok) {
      throw new Error(answer.error?.message ?? `The engine answered ${response.status}.`);
    }
    if (answer.state === 'ready') {
      return { lufs: answer.integratedLufs ?? null, truePeak: answer.truePeakDbtp ?? null };
    }
  }
  throw new Error('The engine is still measuring. Try again in a few minutes.');
}
