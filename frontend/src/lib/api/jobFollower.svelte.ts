// One job as the page follows it: start it, poll it until it ends (more slowly after a lost answer), cancel it.
import { ApiError, errorMessage } from '#lib/api/http.js';
import { cancelJob, getJob, isFinished, type Job } from '#lib/api/jobs.js';

const POLL_MS = 1000;
const MAX_WAIT_MS = 10_000;

export class JobFollower {
  job = $state<Job | null>(null);
  /** Why the server could not be asked; the job's own failure is `job.error`. */
  error = $state<string | null>(null);
  starting = $state(false);
  #timer: ReturnType<typeof setTimeout> | undefined;
  #stopped = false;
  #failures = 0;
  #settle: ((job: Job | null) => void) | undefined;

  /** Starting, or started and not yet ended. */
  get active(): boolean {
    return this.starting || (this.job !== null && !isFinished(this.job));
  }

  /** 0 to 1. */
  get progress(): number {
    return this.job?.progress ?? 0;
  }

  /** Starts a job and follows it; returns once it has started (or could not). */
  async start(begin: () => Promise<Job>): Promise<void> {
    if (this.active) return;
    this.job = null;
    this.error = null;
    this.starting = true;
    try {
      this.job = await begin();
      this.#failures = 0;
      this.#later();
    } catch (e) {
      this.error = errorMessage(e);
      this.#end();
    } finally {
      this.starting = false;
    }
  }

  /**
   * Starts a job and waits for its end. Returns its result when it succeeded; otherwise null, with `error` (or
   * `job.error`) saying why, and nothing after a cancel.
   */
  async run(begin: () => Promise<Job>): Promise<unknown> {
    if (this.active) return null;
    const ended = new Promise<Job | null>((resolve) => (this.#settle = resolve));
    await this.start(begin);
    const job = await ended;
    if (job?.state === 'failed') this.error = job.error ?? 'It did not work.';
    return job?.state === 'succeeded' ? job.result : null;
  }

  async cancel(): Promise<void> {
    if (!this.job) return;
    try {
      await cancelJob(this.job.id);
    } catch (e) {
      this.error = errorMessage(e);
    }
  }

  /** Stops polling (the page is closing); the job itself goes on. */
  stop(): void {
    this.#stopped = true;
    clearTimeout(this.#timer);
    this.#end();
  }

  #end(): void {
    const settle = this.#settle;
    this.#settle = undefined;
    settle?.(this.#stopped ? null : this.job);
  }

  #later(): void {
    if (this.#stopped) return;
    if (!this.job || isFinished(this.job)) return this.#end();
    const wait = Math.min(POLL_MS * 2 ** this.#failures, MAX_WAIT_MS);
    const id = this.job.id;
    this.#timer = setTimeout(() => void this.#poll(id), wait);
  }

  async #poll(id: string): Promise<void> {
    try {
      this.job = await getJob(id);
      this.error = null;
      this.#failures = 0;
    } catch (e) {
      this.error = errorMessage(e);
      this.#failures += 1;
      // The server has no such job (it was removed): no later answer will end it.
      if (e instanceof ApiError && e.status === 404) this.job = null;
    }
    this.#later();
  }
}
