// The chat of one project: its requests, conversation events, edits, assistants and skills, kept current from the
// engine's socket (contracts/scarlet.md §2, §3.7). One per editor, shared through editor/shared.ts.
import {
  expectedQuestionOf,
  type AgentHost,
  type Skill,
  type Task,
  type WsEvent,
} from '@scarlet/shared';
import type { ChatModel } from '@scarlet/timeline';
import type { AssistantView } from '#lib/api/generated/index.js';
import { apiGet } from '#lib/api/http.js';
import { engine, engineError } from '#lib/engine/client.js';
import { engineEvents } from '#lib/engine/events.svelte.js';
import { applyChatEvent, emptyChat, type ChatData } from './chatState.js';
import { defaultModel } from './defaultModel.svelte.js';
import { taskRequest, type RequestOptions, type RequestPlace } from './request.js';
import { skillIdsFor } from './skillMenu.js';

/**
 * The engine's skills, read once for the page and again when one changes. The list is the same for every project and
 * large (each skill with its whole text), so opening an editor does not read it: the composer asks on first use.
 */
let sharedSkills: Promise<Skill[]> | null = null;

function readSkills(fresh = false): Promise<Skill[]> {
  if (fresh) sharedSkills = null;
  sharedSkills ??= engine
    .skills()
    .then((r) => r.skills)
    .catch((e: unknown) => {
      sharedSkills = null;
      throw e;
    });
  return sharedSkills;
}

export class ChatStore {
  readonly projectId: string;
  data = $state.raw<ChatData>(emptyChat());
  hosts = $state.raw<AgentHost[]>([]);
  /** True once the hosts have been read, so an empty list means there are none. */
  hostsLoaded = $state(false);
  skills = $state.raw<Skill[]>([]);
  loading = $state(true);
  error = $state<string | null>(null);
  hostsError = $state<string | null>(null);

  /** Events that arrive while the lists are being read, replayed onto what the read returns. */
  #pending: WsEvent[] | null = null;
  #read = 0;
  /** The composer has been used, so the skills are kept current. */
  #wantsSkills = false;

  constructor(projectId: string) {
    this.projectId = projectId;
  }

  /** Load and follow the project; returns the stop function. */
  start(): () => void {
    const release = engineEvents.subscribe(this.projectId);
    const off = engineEvents.on((event) => this.#onEvent(event as unknown as WsEvent));
    return () => {
      off();
      release();
    };
  }

  async load(): Promise<void> {
    void this.#loadHosts();
    void defaultModel.load(() => apiGet<AssistantView>('/assistant'));
    const read = ++this.#read;
    this.#pending ??= [];
    try {
      const [{ tasks, conversation }, { changes }] = await Promise.all([
        engine.tasks(this.projectId, undefined, 'conversation'),
        engine.changes(this.projectId),
      ]);
      if (read !== this.#read) return;
      let data: ChatData = { tasks, events: conversation ?? {}, changes };
      for (const event of this.#pending) data = applyChatEvent(data, event, this.projectId);
      this.data = data;
      this.error = null;
    } catch (e) {
      if (read === this.#read) this.error = engineError(e);
    } finally {
      if (read === this.#read) {
        this.#pending = null;
        this.loading = false;
      }
    }
  }

  /** Send a new request, or a follow-up in the thread `options` names. Returns the task it became. */
  async send(
    text: string,
    run: ChatModel,
    place: RequestPlace,
    options?: RequestOptions
  ): Promise<Task> {
    const skillIds = await this.#skillIds(text);
    const { task } = await engine.createTask(
      this.projectId,
      taskRequest(text, run, skillIds, place, options)
    );
    this.#taskChanged(task);
    return task;
  }

  /** Answer the question `task` is waiting on. The engine refuses if it now asks something else. */
  async answer(task: Task, text: string): Promise<void> {
    const skillIds = await this.#skillIds(text);
    const result = await engine.answerTask(
      task.id,
      text,
      skillIds.length ? skillIds : undefined,
      undefined,
      { expectedQuestion: expectedQuestionOf(task) }
    );
    this.#taskChanged(result.task);
  }

  async cancel(task: Task): Promise<void> {
    const result = await engine.cancelTask(task.id);
    this.#taskChanged(result.task);
  }

  /** Retry or resume a stopped request, on the model picked now. */
  async retry(task: Task, run: ChatModel | undefined): Promise<Task> {
    const result = await engine.retryTask(task.id, run);
    this.#taskChanged(result.task);
    return result.task;
  }

  async #skillIds(text: string): Promise<string[]> {
    if (!text.includes('/')) return [];
    // A pasted command can be sent before the menu's list arrives.
    if (!this.skills.length) this.skills = await readSkills();
    return skillIdsFor(text, this.skills);
  }

  #taskChanged(task: Task): void {
    this.#apply({ type: 'task.updated', projectId: task.projectId, task });
  }

  #apply(event: WsEvent): void {
    this.#pending?.push(event);
    this.data = applyChatEvent(this.data, event, this.projectId);
  }

  #onEvent(event: WsEvent): void {
    switch (event.type) {
      // Sent after every (re)subscribe: whatever happened while the socket was down is read again.
      case 'project.subscribed':
        if (event.projectId === this.projectId) void this.load();
        break;
      case 'host.updated':
        this.hosts = [...this.hosts.filter((h) => h.id !== event.host.id), event.host];
        break;
      case 'skill.updated':
      case 'skill.deleted':
        if (this.#wantsSkills) void this.#loadSkills(true);
        else sharedSkills = null;
        break;
      default:
        this.#apply(event);
    }
  }

  async #loadHosts(): Promise<void> {
    try {
      this.hosts = (await engine.hosts()).hosts;
      this.hostsLoaded = true;
      this.hostsError = null;
    } catch (e) {
      this.hostsError = engineError(e);
    }
  }

  /** Read the skills for the composer's menu, once; the first focus of the composer asks. */
  wantSkills(): Promise<void> {
    if (this.#wantsSkills) return Promise.resolve();
    this.#wantsSkills = true;
    return this.#loadSkills();
  }

  async #loadSkills(fresh = false): Promise<void> {
    try {
      this.skills = await readSkills(fresh);
    } catch {
      // The menu stays empty; sending a command reads the list again and reports why it can't.
    }
  }
}
