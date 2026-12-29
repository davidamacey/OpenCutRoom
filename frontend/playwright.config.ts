/**
 * End-to-end tests against a running stack. `scripts/e2e.sh` starts a throwaway one, runs these and removes it;
 * against a stack of your own: `BASE_URL=... E2E_PASSWORD=... npm run test:e2e` (it needs e2e/fixtures in its media
 * folder). Screenshots, traces and the report go to e2e/.artifacts/ (git-ignored).
 * The specs that need a language model or a suite service run only with E2E_ASSISTANT=1, E2E_HEARTH=1, E2E_LIBRARY=1,
 * E2E_SPEAKERS=1, E2E_ENGINE=1 or E2E_SEPARATION=1.
 * https://playwright.dev/docs/test-configuration
 */
import { defineConfig, devices } from '@playwright/test';
import { AUTH_FILE, stack } from './e2e/support/env';

// scripts/e2e.sh raises E2E_WORKERS for a whole run on its own stack. Most tests have the app to themselves through a
// project of their own and run side by side. One tagged `@alone` changes the app's settings or opens the list of every
// project: those run after the others, one at a time, and so do the live specs, whose services other work shares.
const workers = Number(process.env.E2E_WORKERS ?? 1);
const alone = /@alone|live-[a-z-]+\.spec\.ts/;

const desktop = {
  name: 'desktop',
  dependencies: ['setup'],
  testIgnore: [
    ...(stack.assistant ? [] : [/live-assistant.*\.spec\.ts/]),
    ...(stack.assistant && stack.transcript ? [] : [/live-assistant-speech\.spec\.ts/]),
    ...(stack.hearth ? [] : [/live-hearth\.spec\.ts/]),
    ...(stack.library ? [] : [/live-library\.spec\.ts/]),
    ...(stack.speakers ? [] : [/live-narration\.spec\.ts/]),
    ...(stack.transcript ? [] : [/live-transcript\.spec\.ts/]),
    ...(stack.engine ? [] : [/live-engine\.spec\.ts/]),
    ...(stack.separation ? [] : [/live-separation\.spec\.ts/]),
  ],
  use: {
    ...devices['Desktop Chrome'],
    viewport: { width: 1440, height: 900 },
    storageState: AUTH_FILE,
  },
};

export default defineConfig({
  testDir: 'e2e',
  outputDir: 'e2e/.artifacts/results',
  reporter: [['list'], ['html', { outputFolder: 'e2e/.artifacts/report', open: 'never' }]],
  workers,
  timeout: 3 * 60_000,
  expect: { timeout: 20_000 },
  use: {
    baseURL: process.env.BASE_URL ?? 'http://localhost:5673',
    // `E2E_CHANNEL=chrome` uses an installed Chrome instead of `npx playwright install chromium`.
    channel: process.env.E2E_CHANNEL,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'setup', testMatch: /auth\.setup\.ts/ },
    ...(workers > 1
      ? [
          { ...desktop, grepInvert: alone, fullyParallel: true },
          {
            ...desktop,
            name: 'alone',
            dependencies: ['setup', 'desktop'],
            grep: alone,
            workers: 1,
          },
        ]
      : [desktop]),
  ],
});
