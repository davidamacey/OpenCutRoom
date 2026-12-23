// One export render of the engine as the page follows it: start it as its owner, wait on the engine until it is over,
// or give the ownership up, which cancels it.
import '#lib/player/secureContext.js';
import { ScarletApiError, type Render, type ScarletClient } from '@scarlet/shared';
import { engine, engineError } from '#lib/engine/client.js';
import type { ExportBody } from './options';

export type RenderEngine = Pick<ScarletClient, 'requestRender' | 'waitForRender' | 'releaseRender'>;

/** How long the engine holds one answer while the render runs, which paces the progress bar. */
const WAIT_SECONDS = 2;
const REQUEST_TIMEOUT_MS = 30_000;
const MAX_PAUSE_MS = 10_000;

const running = (render: Render | null) =>
  render?.state === 'queued' || render?.state === 'running';

const pause = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener(
      'abort',
      () => {
        clearTimeout(timer);
        resolve();
      },
      { once: true }
    );
  });

export class RenderRun {
  render = $state.raw<Render | null>(null);
  error = $state<string | null>(null);
  starting = $state(false);
  #owner = '';
  #following = new AbortController();
  readonly #engine: RenderEngine;

  constructor(from: RenderEngine = engine) {
    this.#engine = from;
  }

  get active(): boolean {
    return this.starting || running(this.render);
  }

  async start(projectId: string, body: ExportBody): Promise<void> {
    if (this.active) return;
    this.stop();
    this.#following = new AbortController();
    this.#owner = crypto.randomUUID();
    this.render = null;
    this.error = null;
    this.starting = true;
    try {
      const { render } = await this.#engine.requestRender(projectId, {
        ...body,
        owner: this.#owner,
      });
      this.render = render;
      void this.#follow(render.id, this.#following.signal);
    } catch (e) {
      this.error = engineError(e);
    } finally {
      this.starting = false;
    }
  }

  async cancel(): Promise<void> {
    if (!this.render) return;
    try {
      await this.#engine.releaseRender(this.render.id, this.#owner);
      this.stop();
      this.render = null;
    } catch (e) {
      this.error = engineError(e);
    }
  }

  /** Stop asking (the page is closing); the render itself goes on. */
  stop(): void {
    this.#following.abort();
  }

  async #follow(id: string, signal: AbortSignal): Promise<void> {
    let failures = 0;
    while (!signal.aborted && running(this.render)) {
      try {
        const answer = await this.#engine.waitForRender(
          id,
          WAIT_SECONDS,
          AbortSignal.any([signal, AbortSignal.timeout(REQUEST_TIMEOUT_MS)])
        );
        if (signal.aborted) return;
        this.render = answer.render;
        this.error = null;
        failures = 0;
        // An engine that is shutting down answers at once.
        if (answer.waited === false) await pause(WAIT_SECONDS * 1000, signal);
      } catch (e) {
        if (signal.aborted) return;
        this.error = engineError(e);
        if (e instanceof ScarletApiError && e.status === 404) {
          this.render = null;
          return;
        }
        await pause(Math.min(1000 * 2 ** failures++, MAX_PAUSE_MS), signal);
      }
    }
  }
}
