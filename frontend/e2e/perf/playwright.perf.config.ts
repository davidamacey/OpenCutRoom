/**
 * The perf run: one heavy project, every editor scenario measured, a table printed. Not in the default e2e run (its
 * files end in .perf.ts). Measure a production build, not the dev server:
 *   npx vite build && npx vite preview --port 5188 --strictPort   (proxies to cutroom like the dev server)
 *   BASE_URL=http://127.0.0.1:5188 E2E_PASSWORD=... npx playwright test -c e2e/perf/playwright.perf.config.ts
 * https://playwright.dev/docs/test-configuration
 */
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: /.*\.perf\.ts$/,
  outputDir: '../.artifacts/perf-results',
  reporter: [['list']],
  workers: 1,
  use: {
    ...devices['Desktop Chrome'],
    baseURL: process.env.BASE_URL ?? 'http://127.0.0.1:5188',
    channel: process.env.E2E_CHANNEL,
    viewport: { width: 1600, height: 1000 },
    // A gesture that cannot find its target fails the scenario instead of waiting out the test.
    actionTimeout: 15_000,
  },
});
