// The still of the paused frame while a grade is being set. The engine draws it, with the change laid on the saved
// video and not saved. One is drawn at a time; of those asked for meanwhile only the newest follows.
import { engineError } from '#lib/engine/errors.js';

export interface StillRequest {
  /** The clip and moment the picture is of: another one drops the picture shown. */
  subject: string;
  /** What is drawn there. The same as last asked for is not asked again. */
  drawn: string;
  load: (signal: AbortSignal) => Promise<string>;
}

export class LatestStill {
  image = $state<string | null>(null);
  error = $state<string | null>(null);
  loading = $state(false);
  #asked: StillRequest | null = null;
  #next: StillRequest | null = null;
  #running: AbortController | null = null;

  want(request: StillRequest | null): void {
    if (!request || request.subject !== this.#asked?.subject) this.#drop();
    else if (request.drawn === this.#asked.drawn) return;
    this.#asked = request;
    if (!request) return;
    if (this.#running) this.#next = request;
    else void this.#draw(request);
  }

  #drop(): void {
    this.#running?.abort();
    this.#running = null;
    this.#next = null;
    this.image = null;
    this.error = null;
    this.loading = false;
  }

  async #draw(request: StillRequest): Promise<void> {
    const controller = new AbortController();
    this.#running = controller;
    this.loading = true;
    let image: string | null = null;
    let error: unknown;
    try {
      image = await request.load(controller.signal);
    } catch (e) {
      error = e;
    }
    // Another frame was wanted meanwhile: this answer is nobody's.
    if (this.#running !== controller) return;
    this.#running = null;
    // Shown even with a newer one waiting, so the picture moves while the control does.
    if (image !== null) {
      this.image = image;
      this.error = null;
    }
    const next = this.#next;
    this.#next = null;
    if (next) return this.#draw(next);
    this.loading = false;
    if (image === null) {
      this.error = engineError(error);
      // Asked again, the same request is tried again.
      this.#asked = { ...request, drawn: '' };
    }
  }
}
