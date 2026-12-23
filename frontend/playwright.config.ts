/**
 * End-to-end tests against a running stack: `BASE_URL=http://localhost:5473 npm run test:e2e`.
 * Screenshots, traces and the report go to e2e/.artifacts/ (git-ignored).
 * `E2E_CHANNEL=chrome` uses an installed Chrome instead of `npx playwright install chromium`.
 * https://playwright.dev/docs/test-configuration
 */
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  outputDir: 'e2e/.artifacts/results',
  reporter: [['list'], ['html', { outputFolder: 'e2e/.artifacts/report', open: 'never' }]],
  // One GPU worker runs one job at a time, so the tests run one at a time too.
  workers: 1,
  // A cold model load is part of a job.
  timeout: 15 * 60_000,
  expect: { timeout: 20_000 },
  use: {
    baseURL: process.env.BASE_URL ?? 'http://localhost:5473',
    channel: process.env.E2E_CHANNEL,
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'desktop',
      testIgnore: /safari\.spec\.ts/,
      use: {
        ...devices['Desktop Chrome'],
        viewport: { width: 1440, height: 900 },
        permissions: ['microphone'],
        // A synthetic microphone for the recording flow.
        launchOptions: {
          args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'],
        },
      },
    },
    {
      // `npx playwright install webkit`
      name: 'safari',
      testMatch: /safari\.spec\.ts/,
      use: { ...devices['Desktop Safari'], channel: undefined },
    },
  ],
});
