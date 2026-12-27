// Everything the browser complains about during a test: console errors, uncaught errors, requests that failed and
// responses of 400 and above. A test fails on any of them that allowlist.json (or the test itself) does not explain.
import { readFileSync } from 'node:fs';
import type { BrowserContext } from '@playwright/test';

interface Allowed {
  pattern: RegExp;
  reason: string;
}

const listed: Allowed[] = (
  JSON.parse(readFileSync(new URL('../allowlist.json', import.meta.url), 'utf8')) as {
    pattern: string;
    reason: string;
  }[]
).map(({ pattern, reason }) => ({ pattern: new RegExp(pattern), reason }));

/** The address without the host, so a pattern does not depend on where the stack listens. */
const path = (url: string): string => {
  const { pathname, search } = new URL(url);
  return pathname + search;
};

export class Monitor {
  readonly #seen: string[] = [];
  readonly #allowed: Allowed[] = [...listed];

  constructor(context: BrowserContext) {
    context.on('console', (message) => {
      if (message.type() !== 'error') return;
      // Chromium's own line for a failed load has no address; the two request listeners below report it with one.
      if (message.text().startsWith('Failed to load resource:')) return;
      this.#seen.push(`console.error ${message.text()}`);
    });
    context.on('weberror', (error) => this.#seen.push(`pageerror ${error.error().message}`));
    context.on('requestfailed', (request) => {
      // Leaving a page cancels its font downloads. A font that is really missing answers with an HTTP error instead.
      if (request.resourceType() === 'font' && request.failure()?.errorText === 'net::ERR_ABORTED')
        return;
      this.#seen.push(
        `requestfailed ${request.resourceType()} ${request.method()} ${path(request.url())} ${request.failure()?.errorText ?? ''}`
      );
    });
    context.on('response', (response) => {
      if (response.status() < 400) return;
      this.#seen.push(
        `http ${response.status()} ${response.request().method()} ${path(response.url())}`
      );
    });
  }

  /** Expect a complaint in this test only. */
  allow(pattern: RegExp, reason: string): void {
    this.#allowed.push({ pattern, reason });
  }

  get problems(): string[] {
    return this.#seen.filter((line) => !this.#allowed.some((a) => a.pattern.test(line)));
  }
}
