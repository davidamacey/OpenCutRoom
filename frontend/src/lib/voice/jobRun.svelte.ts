// One voice job as the page follows it: start it, poll it until it ends, cancel it.
import { cancelJob, getJob, type Job } from './api.js';

const POLL_MS = 1000;
const MAX_FAILED_POLLS = 5;

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));
const ended = (job: Job) => job.state !== 'queued' && job.state !== 'running';

export class JobRun {
  job = $state<Job | null>(null);
  error = $state<string | null>(null);
  busy = $state(false);
  #stopped = false;

  /** 0 to 1. */
  get progress(): number {
    return this.job?.progress ?? 0;
  }

  /**
   * Starts a job and waits for its end. Returns its result when it succeeded; otherwise null, with
   * `error` saying why (no error after a cancel).
   */
  async run(begin: () => Promise<Job>): Promise<unknown> {
    if (this.busy) return null;
    this.busy = true;
    this.error = null;
    this.job = null;
    try {
      let job = await begin();
      this.job = job;
      let failures = 0;
      while (!ended(job)) {
        await new Promise((resolve) => setTimeout(resolve, POLL_MS));
        if (this.#stopped) return null;
        try {
          job = await getJob(job.id);
          this.job = job;
          failures = 0;
        } catch (e) {
          failures += 1;
          if (failures >= MAX_FAILED_POLLS) throw e;
        }
      }
      if (job.state === 'succeeded') return job.result;
      if (job.state === 'failed') this.error = job.error ?? 'It did not work.';
      return null;
    } catch (e) {
      this.error = text(e);
      return null;
    } finally {
      this.busy = false;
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

  /** Stops polling; the job itself goes on. */
  stop(): void {
    this.#stopped = true;
  }
}
