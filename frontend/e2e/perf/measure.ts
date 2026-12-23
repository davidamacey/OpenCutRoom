// What one perf scenario cost in the page: main-thread time from the Chrome DevTools Protocol's Performance domain,
// long tasks, frame times, the slowest input-to-paint (Event Timing, as INP measures it), DOM changes, requests and the
// heap. On a loaded host the wall times swing with the load; the main thread's own time (script, layout, style) and the
// counts (DOM changes, requests) are the steadier measures of the page's work.
// https://chromedevtools.github.io/devtools-protocol/tot/Performance/
// https://developer.mozilla.org/en-US/docs/Web/API/PerformanceEventTiming
import type { CDPSession, Page } from '@playwright/test';

export interface Result {
  scenario: string;
  /** Wall time of the scenario. */
  ms: number;
  scriptMs: number;
  layoutMs: number;
  styleMs: number;
  longTasks: number;
  longTaskMs: number;
  frames: number;
  /** 95th percentile and worst time between frames. */
  p95FrameMs: number;
  maxFrameMs: number;
  /** Worst input-to-next-paint. */
  inputMs: number;
  /** DOM changes (MutationObserver records): how much the page redrew, whatever the load. */
  mutations: number;
  requests: number;
  heapMb: number;
  domNodes: number;
}

interface Probe {
  longTasks: number[];
  frames: number[];
  inputs: number[];
  mutations: number;
  running: boolean;
}

/** Installed once per document: the page keeps its own long tasks, frames, input delays and DOM changes. */
const PROBE = () => {
  const w = window as unknown as { __perf?: Probe };
  if (w.__perf) return;
  const perf: Probe = { longTasks: [], frames: [], inputs: [], mutations: 0, running: false };
  w.__perf = perf;
  new MutationObserver((records) => {
    if (perf.running) perf.mutations += records.length;
  }).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) perf.longTasks.push(entry.duration);
  }).observe({ type: 'longtask' });
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) perf.inputs.push(entry.duration);
  }).observe({ type: 'event', durationThreshold: 16 } as PerformanceObserverInit);
  let last = 0;
  const tick = (now: number) => {
    if (last && perf.running) perf.frames.push(now - last);
    last = now;
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
};

type Metrics = Record<string, number>;

async function metrics(cdp: CDPSession): Promise<Metrics> {
  const { metrics: list } = await cdp.send('Performance.getMetrics');
  return Object.fromEntries(list.map((m) => [m.name, m.value]));
}

const pct = (values: number[], p: number) => {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))];
};

export class Meter {
  readonly results: Result[] = [];
  #requests = 0;

  private constructor(
    private readonly page: Page,
    private readonly cdp: CDPSession
  ) {
    page.on('request', () => this.#requests++);
  }

  static async attach(page: Page): Promise<Meter> {
    await page.addInitScript(PROBE);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Performance.enable', { timeDomain: 'threadTicks' });
    return new Meter(page, cdp);
  }

  /**
   * Run `act` as one scenario and keep its numbers. With PERF_ONLY (a pattern) only the scenarios it matches run, so a
   * loaded host runs one at a time; `always` marks the setup scenario every run needs.
   */
  async measure(
    scenario: string,
    act: () => Promise<void>,
    always = false
  ): Promise<Result | null> {
    const only = process.env.PERF_ONLY;
    if (only && !always && !new RegExp(only, 'i').test(scenario)) return null;
    await this.page.evaluate(PROBE);
    await this.page.evaluate(() => {
      const perf = (window as unknown as { __perf: Record<string, unknown> }).__perf;
      Object.assign(perf, { longTasks: [], frames: [], inputs: [], mutations: 0, running: true });
    });
    const before = await metrics(this.cdp);
    const requests = this.#requests;
    const started = Date.now();
    await act();
    // The last frame and any work it set off land before the reading.
    await this.page.evaluate(
      () => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 50)))
    );
    const ms = Date.now() - started;
    const after = await metrics(this.cdp);
    const probe = await this.page.evaluate(() => {
      const perf = (window as unknown as { __perf: Probe }).__perf;
      perf.running = false;
      return perf;
    });
    const diff = (name: string) => ((after[name] ?? 0) - (before[name] ?? 0)) * 1000;
    const result: Result = {
      scenario,
      ms,
      scriptMs: Math.round(diff('ScriptDuration')),
      layoutMs: Math.round(diff('LayoutDuration')),
      styleMs: Math.round(diff('RecalcStyleDuration')),
      longTasks: probe.longTasks.length,
      longTaskMs: Math.round(probe.longTasks.reduce((a, b) => a + b, 0)),
      frames: probe.frames.length,
      p95FrameMs: Math.round(pct(probe.frames, 0.95)),
      maxFrameMs: Math.round(Math.max(0, ...probe.frames)),
      inputMs: Math.round(Math.max(0, ...probe.inputs)),
      mutations: probe.mutations,
      requests: this.#requests - requests,
      heapMb: Math.round((after.JSHeapUsedSize ?? 0) / 1e5) / 10,
      domNodes: after.Nodes ?? 0,
    };
    this.results.push(result);
    // Each row as it comes, so a run cut short still says what it measured.
    console.log(JSON.stringify(result));
    return result;
  }

  /** The table, as printed at the end of the run. */
  table(): string {
    const columns = Object.keys(this.results[0] ?? {}) as (keyof Result)[];
    const rows = this.results.map((r) => columns.map((c) => String(r[c])));
    const widths = columns.map((c, i) => Math.max(c.length, ...rows.map((r) => r[i].length)));
    const line = (cells: string[]) =>
      cells.map((cell, i) => (i ? cell.padStart(widths[i]) : cell.padEnd(widths[i]))).join('  ');
    return [line(columns), ...rows.map(line)].join('\n');
  }
}
