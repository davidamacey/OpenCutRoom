// One WebSocket to the engine through cutroom (/engine/ws; the proxy adds the token). Per-project subscription;
// there is no timeline event, so listeners refetch on `project.updated` (contracts/scarlet.md §2).
import { authSession, toLogin } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';

export interface EngineEvent {
  type: string;
  projectId?: string;
  [key: string]: unknown;
}
type Listener = (event: EngineEvent) => void;

const RETRY_MS = [1000, 2000, 5000, 10000];
/** Failed opens in a row before asking whether the session is still good. */
const PROBE_AFTER = 3;

class EngineEvents {
  connected = $state(false);
  #socket: WebSocket | null = null;
  #listeners = new Set<Listener>();
  #projects = new Map<string, number>();
  #attempt = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #paused = false;

  /** Listen to every event; returns the unsubscribe function. */
  on(listener: Listener): () => void {
    this.#listeners.add(listener);
    this.#ensure();
    return () => this.#listeners.delete(listener);
  }

  /** Receive a project's events while held; returns the release function. */
  subscribe(projectId: string): () => void {
    const held = (this.#projects.get(projectId) ?? 0) + 1;
    this.#projects.set(projectId, held);
    if (held === 1) this.#send({ type: 'subscribe', projectId });
    this.#ensure();
    return () => {
      const left = (this.#projects.get(projectId) ?? 1) - 1;
      if (left > 0) return void this.#projects.set(projectId, left);
      this.#projects.delete(projectId);
      this.#send({ type: 'unsubscribe', projectId });
    };
  }

  /** Closes the socket and keeps it closed, for a sign-out: the server refuses it from then on. */
  pause() {
    this.#paused = true;
    clearTimeout(this.#timer);
    this.#socket?.close();
  }

  /** Connects again after `pause`, when the sign-out failed. */
  resume() {
    this.#paused = false;
    if (this.#listeners.size || this.#projects.size) this.#ensure();
  }

  #ensure() {
    if (this.#paused || this.#socket || typeof WebSocket === 'undefined') return;
    const socket = new WebSocket(`${ENGINE_BASE.replace(/^http/, 'ws')}/ws`);
    this.#socket = socket;
    socket.onopen = () => {
      this.connected = true;
      this.#attempt = 0;
      for (const projectId of this.#projects.keys()) this.#send({ type: 'subscribe', projectId });
    };
    socket.onmessage = (message) => {
      let event: EngineEvent;
      try {
        event = JSON.parse(String(message.data)) as EngineEvent;
      } catch {
        return;
      }
      for (const listener of this.#listeners) listener(event);
    };
    socket.onclose = () => {
      this.connected = false;
      this.#socket = null;
      clearTimeout(this.#timer);
      if (this.#paused) return;
      const wait = RETRY_MS[Math.min(this.#attempt++, RETRY_MS.length - 1)];
      this.#timer = setTimeout(() => this.#ensure(), wait);
      if (this.#attempt >= PROBE_AFTER) void this.#probe();
    };
  }

  /**
   * A refused WebSocket upgrade looks like any close, so an expired session would reconnect forever. HTTP calls go to
   * the login page on a 401; after a few failed opens the socket asks the server the same way.
   */
  async #probe() {
    try {
      const session = await authSession();
      if (session.mode === 'password' && !session.signed_in) {
        clearTimeout(this.#timer);
        toLogin();
      }
    } catch {
      // The server is down, not the session: keep trying to reconnect.
    }
  }

  #send(body: object) {
    if (this.#socket?.readyState === WebSocket.OPEN) this.#socket.send(JSON.stringify(body));
  }
}

export const engineEvents = new EngineEvents();
