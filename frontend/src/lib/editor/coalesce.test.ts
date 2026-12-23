import { describe, expect, it } from 'vitest';
import { coalesce } from './coalesce.js';

function gate() {
  const releases: (() => void)[] = [];
  let runs = 0;
  const run = () => {
    runs++;
    return new Promise<void>((resolve) => releases.push(resolve));
  };
  const next = async () => {
    releases.shift()?.();
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { run, next, runs: () => runs };
}

describe('coalesce', () => {
  it('runs one follow-up for any number of calls made during a run', async () => {
    const reads = gate();
    const reload = coalesce(reads.run);
    void reload();
    void reload();
    void reload();
    expect(reads.runs()).toBe(1);
    await reads.next();
    expect(reads.runs()).toBe(2);
    await reads.next();
    expect(reads.runs()).toBe(2);
  });

  it('starts again after it has finished', async () => {
    const reads = gate();
    const reload = coalesce(reads.run);
    void reload();
    await reads.next();
    void reload();
    expect(reads.runs()).toBe(2);
  });
});
