// One export job as the page follows it: start it, poll it until it ends, cancel it.
import { cancelJob, getJob, type Job } from './api.js';

const POLL_MS = 1000;
const MAX_WAIT_MS = 10_000;

export function isFinished(job: Job): boolean {
  return job.state === 'succeeded' || job.state === 'failed' || job.state === 'cancelled';
}

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

export class JobRun {
  job = $state<Job | null>(null);
  /** Why the server could not be asked; the job's own failure is `job.error`. */
  error = $state<string | null>(null);
  starting = $state(false);
  #timer: ReturnType<typeof setTimeout> | undefined;
  #stopped = false;
  #failures = 0;

  get active(): boolean {
    return this.starting || (this.job !== null && !isFinished(this.job));
  }

  async start(begin: () => Promise<Job>): Promise<void> {
    if (this.active) return;
    this.job = null;
    this.error = null;
    this.starting = true;
    try {
      this.job = await begin();
      this.#later();
    } catch (e) {
      this.error = text(e);
    } finally {
      this.starting = false;
    }
  }

  async cancel(): Promise<void> {
    if (!this.job) return;
    try {
      await cancelJob(this.job.id);
    } catch (e) {
      this.error = text(e);
    }
  }

  /** Stop polling; the job itself goes on. */
  stop(): void {
    this.#stopped = true;
    clearTimeout(this.#timer);
  }

  #later(): void {
    if (this.#stopped || !this.job || isFinished(this.job)) return;
    const wait = Math.min(POLL_MS * 2 ** this.#failures, MAX_WAIT_MS);
    this.#timer = setTimeout(() => void this.#poll(this.job!.id), wait);
  }

  async #poll(id: string): Promise<void> {
    try {
      this.job = await getJob(id);
      this.error = null;
      this.#failures = 0;
    } catch (e) {
      this.error = text(e);
      this.#failures += 1;
    }
    this.#later();
  }
}
