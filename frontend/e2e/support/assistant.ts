// Asking a real model for an edit through the chat, for the specs that run with E2E_ASSISTANT=1.
import { expect, type Locator, type Page } from '@playwright/test';
import type { Project } from './project';

/** How long one request may take. */
export const ANSWER_MS = 5 * 60_000;

/** Send `text` to the assistant from the editor the page shows, on the cheapest model on offer. */
export async function ask(page: Page, text: string): Promise<Locator> {
  const assistant = page.getByRole('region', { name: 'Assistant' });
  await page.getByRole('tab', { name: 'Assistant', exact: true }).click();
  const model = assistant.getByRole('combobox', { name: 'Model' });
  await expect(model).toBeVisible();
  const cheap = model.locator('option').filter({ hasText: /haiku/i }).first();
  if (await cheap.count()) await model.selectOption((await cheap.getAttribute('value')) ?? '');
  await assistant.getByRole('combobox', { name: /^(Describe an edit|Reply)/ }).fill(text);
  await assistant.getByRole('button', { name: 'Send' }).click();
  return assistant;
}

interface Task {
  id: string;
  kind: string;
  state: string;
  createdAt: string;
}

async function allTasks(page: Page, project: Project): Promise<Task[]> {
  const response = await page.request.get(`/engine/api/projects/${project.id}/tasks`);
  await expect(response).toBeOK();
  const body = (await response.json()) as { tasks: Task[] };
  return body.tasks.sort((a, b) => a.createdAt.localeCompare(b.createdAt));
}

/** The assistant's tasks of a project, the newest last. */
const tasks = async (page: Page, project: Project): Promise<Task[]> =>
  (await allTasks(page, project)).filter((task) => task.kind !== 'transcribe');

/** Wait until every file of the project has its transcript: without a GPU that takes far longer than a request. */
export async function transcribed(page: Page, project: Project, timeout: number): Promise<void> {
  await expect
    .poll(
      async () => {
        const made = (await allTasks(page, project)).filter((task) => task.kind === 'transcribe');
        return made.length > 0 && made.every((task) => task.state === 'done');
      },
      { timeout, intervals: [5_000] }
    )
    .toBe(true);
}

/** `ask`, then wait for the run it started to finish, so what follows reads the timeline it left. */
export async function askAndWait(page: Page, project: Project, text: string): Promise<void> {
  const before = (await tasks(page, project)).length;
  await ask(page, text);
  await expect
    .poll(
      async () => {
        const all = await tasks(page, project);
        return all.length > before ? all[all.length - 1].state : 'not started';
      },
      { timeout: ANSWER_MS, intervals: [3_000] }
    )
    .toBe('done');
}
