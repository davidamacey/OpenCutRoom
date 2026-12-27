// One study as the page holds it: the engine's record, its latest run, and what the editor does to it.
import type { LearnSession, Task } from '@scarlet/shared';
import { extractUrlsFromMessage, learnStudyName } from '@scarlet/shared';
import type { ChatModel } from '@scarlet/timeline';
import { engine, engineError } from '#lib/engine/client.js';

export class Study {
  session = $state.raw<LearnSession | null>(null);
  task = $state.raw<Task | undefined>(undefined);
  error = $state<string | null>(null);
  /** Why the last read failed. Kept apart, so a poll never clears why a change failed. */
  readError = $state<string | null>(null);
  /** What the editor is waiting for, in words; empty when nothing is under way. */
  busy = $state('');
  /** Counts reads, so polling goes on after one that failed. */
  reads = $state(0);
  /** A read that started before the last change is stale and is dropped. */
  #changed = 0;

  constructor(readonly id: string) {}

  async load(): Promise<void> {
    const at = this.#changed;
    try {
      const { learnSession, edits } = await engine.learnSession(this.id);
      if (at === this.#changed) {
        this.session = learnSession;
        this.task = edits?.at(-1);
        this.readError = null;
      }
    } catch (e) {
      this.readError = engineError(e);
    } finally {
      this.reads += 1;
    }
  }

  /** Uploads one after another; one that is refused stops none of the others. */
  async upload(files: readonly File[]): Promise<void> {
    const failed: string[] = [];
    for (const file of files) {
      const problem = await this.#change(`Adding ${file.name}`, async () => {
        this.session = (await engine.uploadLearnVideo(this.id, file)).learnSession;
      });
      if (problem) failed.push(`${file.name}: ${problem}`);
    }
    if (failed.length) this.error = failed.join(' · ');
  }

  /** `true` once every link in `text` is added. */
  async addLinks(text: string): Promise<boolean> {
    const { urls } = extractUrlsFromMessage(text);
    if (!urls.length) {
      this.error = 'Paste a web address that starts with https://.';
      return false;
    }
    for (const url of urls) {
      const problem = await this.#change('Adding the link', async () => {
        this.session = (await engine.addLearnVideoUrl(this.id, { url })).learnSession;
      });
      if (problem) return false;
    }
    return true;
  }

  removeVideo(videoId: string) {
    return this.#change('Removing the video', async () => {
      this.session = (await engine.deleteLearnVideo(this.id, videoId)).learnSession;
    });
  }

  run(run: ChatModel, prompt: string, videoIds: string[]) {
    return this.#change('Starting', async () => {
      this.task = (await engine.runLearn(this.id, { ...run, prompt, videoIds })).task;
    });
  }

  answer(taskId: string, text: string) {
    return this.#change('Sending', async () => {
      this.task = (await engine.answerTask(taskId, text)).task;
    });
  }

  cancel(taskId: string) {
    return this.#change('Stopping', async () => {
      this.task = (await engine.cancelTask(taskId)).task;
    });
  }

  /** Keeps the draft as a style and a skill. `true` when saved. */
  async save(name: string): Promise<boolean> {
    const slug = learnStudyName(name);
    if (!slug) {
      this.error = 'Give the style a name with letters or numbers.';
      return false;
    }
    const problem = await this.#change('Saving', async () => {
      this.session = (await engine.saveLearnToLibrary(this.id, { name: slug })).learnSession;
    });
    return !problem;
  }

  /** Runs one change and returns why it failed, if it did. */
  async #change(label: string, action: () => Promise<void>): Promise<string | undefined> {
    this.busy = label;
    this.error = null;
    this.#changed += 1;
    try {
      await action();
      return undefined;
    } catch (e) {
      this.error = engineError(e);
      return this.error;
    } finally {
      this.#changed += 1;
      this.busy = '';
      this.reads += 1;
    }
  }
}
