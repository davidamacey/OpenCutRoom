// The generation queue of one project: submit, follow while anything is running, cancel and retry.
import { errorMessage } from '#lib/api/http.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { cancelJob, generate, listJobs } from './api.js';
import { finished, generationJobs, isActive, readRequests, remember } from './jobs.js';
import type { GenRequest, Job } from './types.js';

const POLL_MS = 2000;

export class GenQueue {
  jobs = $state.raw<Job[]>([]);
  error = $state<string | null>(null);
  #requests = $state.raw(readRequests(null));
  #timer: ReturnType<typeof setTimeout> | undefined;
  #stopped = false;

  constructor(readonly projectId: string) {}

  /** Load and follow the queue; returns the stop function. */
  start(): () => void {
    this.#stopped = false;
    this.#requests = readRequests(localStorage.getItem(this.#key));
    void this.refresh();
    return () => {
      this.#stopped = true;
      clearTimeout(this.#timer);
    };
  }

  get #key() {
    return `cutroom.gen.requests.${this.projectId}`;
  }

  /** What was asked for, when this browser sent it. */
  request(jobId: string): GenRequest | undefined {
    return this.#requests.find(([id]) => id === jobId)?.[1];
  }

  async refresh(): Promise<void> {
    clearTimeout(this.#timer);
    try {
      const next = generationJobs((await listJobs(this.projectId)).items, this.projectId);
      for (const job of finished(this.jobs, next)) {
        toast.success(
          job.result?.change_id
            ? "The clip for the gap waits in the editor's Review. Keep it to put it in the cut."
            : 'Generated.'
        );
      }
      this.jobs = next;
      this.error = null;
    } catch (e) {
      this.error = errorMessage(e);
    }
    if (!this.#stopped && (this.error !== null || this.jobs.some(isActive))) {
      clearTimeout(this.#timer);
      this.#timer = setTimeout(() => void this.refresh(), POLL_MS);
    }
  }

  /** Queue a request; false when the server refused it. */
  async submit(request: GenRequest): Promise<boolean> {
    try {
      const job = await generate(this.projectId, request);
      this.#requests = remember(this.#requests, job.id, request);
      localStorage.setItem(this.#key, JSON.stringify(this.#requests));
      this.jobs = [job, ...this.jobs.filter((j) => j.id !== job.id)];
      void this.refresh();
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  }

  async cancel(jobId: string): Promise<void> {
    try {
      await cancelJob(jobId);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    await this.refresh();
  }

  async retry(jobId: string): Promise<void> {
    const request = this.request(jobId);
    if (request) await this.submit(request);
  }
}
