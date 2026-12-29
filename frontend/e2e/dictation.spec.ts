/**
 * Speaking to the assistant: Chromium's fake microphone plays fixtures/dictation.wav (the start of fixtures/talk.m4a,
 * made speech, see live-engine.spec.ts) and the words land in the message box, unsent unless Send is pressed. The stack
 * has no transcriber by default, so the engine's answer is stubbed; with E2E_TRANSCRIPT=1 the built-in one reads the recording.
 * https://playwright.dev/docs/api/class-testoptions#test-options-launch-options
 */
import type { Page } from '@playwright/test';
import { openEditor } from './support/editor';
import { fixture, stack } from './support/env';
import { expect, test } from './support/test';

test.use({
  launchOptions: {
    args: [
      '--use-fake-device-for-media-stream',
      // The headless browser has no permission prompt, and refuses the microphone without this.
      '--use-fake-ui-for-media-stream',
      `--use-file-for-fake-audio-capture=${fixture('dictation.wav')}`,
    ],
  },
});

const SPEECH = '**/engine/api/speech';
// The first dictation downloads the model.
const WORDS_MS = 15 * 60_000;

const box = (page: Page) => page.getByRole('combobox', { name: 'Describe an edit' });

/** Answers for the engine, and keeps what the page sent it. */
async function stubSpeech(page: Page, words: string): Promise<string[]> {
  const uploads: string[] = [];
  await page.route(`${SPEECH}/warm`, (route) => route.fulfill({ status: 204 }));
  await page.route(SPEECH, async (route) => {
    uploads.push(route.request().postDataBuffer()?.toString('latin1') ?? '');
    await route.fulfill({ json: { text: words } });
  });
  return uploads;
}

test('a click starts and stops it, and the words wait in the box', async ({ page, project }) => {
  test.setTimeout(WORDS_MS + 60_000);
  const uploads = stack.transcript ? null : await stubSpeech(page, 'Cut the pauses.');
  await openEditor(page, project);
  await page.getByRole('button', { name: 'Dictate', exact: true }).click();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await page.waitForTimeout(5000);
  await page.getByRole('button', { name: 'Stop and write it down' }).click();
  if (uploads) {
    await expect(box(page)).toHaveValue('Cut the pauses.');
    expect(uploads).toHaveLength(1);
    expect(uploads[0]).toContain('audio/webm');
    // Five seconds of real sound, not an empty container.
    expect(uploads[0]!.length).toBeGreaterThan(5000);
  } else {
    await expect(box(page)).toHaveValue(/[a-z]{3,} [a-z]{3,}/i, { timeout: WORDS_MS });
  }
  await expect(page.getByRole('button', { name: 'Dictate', exact: true })).toBeEnabled();
});

test('holding Alt+V talks, and Escape throws it away', async ({ page, project }) => {
  const uploads = await stubSpeech(page, 'add captions');
  await openEditor(page, project);
  await box(page).fill('Please');
  await page.keyboard.down('Alt');
  await page.keyboard.down('KeyV');
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await page.waitForTimeout(1000);
  await page.keyboard.up('KeyV');
  await page.keyboard.up('Alt');
  await expect(box(page)).toHaveValue('Please add captions');

  await page.getByRole('button', { name: 'Dictate', exact: true }).click();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Dictate', exact: true })).toBeVisible();
  expect(uploads).toHaveLength(1);
  await expect(box(page)).toHaveValue('Please add captions');
});

/** An assistant that takes requests, whatever the stack has; answers the instructions the page sent it. */
async function stubAssistant(page: Page): Promise<string[]> {
  const sent: string[] = [];
  const agents = [{ id: 'claude', installed: true, loggedIn: true, models: ['haiku'] }];
  await page.route('**/engine/api/hosts', (route) =>
    route.fulfill({ json: { hosts: [{ id: 'hst_e2e', online: true, agents }] } })
  );
  // No default model of the stack's own: it might be one the stubbed host does not offer.
  await page.route('**/api/assistant', async (route) => {
    const response = await route.fetch();
    await route.fulfill({
      response,
      json: { ...(await response.json()), default_model: { choice: null } },
    });
  });
  await page.route('**/engine/api/projects/*/tasks', async (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    const { instruction } = route.request().postDataJSON() as { instruction: string };
    sent.push(instruction);
    const task = {
      id: 'tsk_e2e',
      projectId: route.request().url().split('/').at(-2),
      kind: 'edit',
      agent: 'claude',
      instruction,
      context: {},
      state: 'done',
      createdBy: { type: 'human', id: 'usr_e2e', name: 'You' },
      changeIds: [],
      createdAt: new Date().toISOString(),
    };
    await route.fulfill({ json: { task } });
  });
  return sent;
}

test('Send during a recording ends it and sends the words once', async ({ page, project }) => {
  await stubSpeech(page, 'add captions');
  const sent = await stubAssistant(page);
  await openEditor(page, project);
  await box(page).fill('Please');
  await page.getByRole('button', { name: 'Dictate', exact: true }).click();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await page.waitForTimeout(1000);
  const assistant = page.getByRole('region', { name: 'Assistant' });
  await assistant.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(assistant.getByRole('combobox', { name: /^(Describe an edit|Reply)$/ })).toHaveValue(
    ''
  );
  expect(sent).toEqual(['Please add captions']);
});
