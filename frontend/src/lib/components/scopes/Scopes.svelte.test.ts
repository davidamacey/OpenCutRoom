// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import Scopes from './Scopes.svelte';

const holder = vi.hoisted(() => ({ session: null as unknown }));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => holder.session }));

const cut = timeline([track('V1', 'video', [media('a', 0, 0, 4)])]);
let session: { playhead: number; playing: boolean };

beforeEach(() => {
  vi.useFakeTimers();
  const state = $state({
    projectId: 'p1',
    project: { id: 'p1', settings: { fps: 30 } },
    timeline: cut,
    playhead: 1,
    playing: false,
  });
  session = holder.session = state;
});
afterEach(() => {
  vi.useRealTimers();
});

function wait(ms: number) {
  vi.advanceTimersByTime(ms);
  flushSync();
}

function open() {
  const target = mountUi(Scopes as never);
  const toggle = [...target.querySelectorAll('button')].find(
    (b) => b.textContent!.trim() === 'Scopes'
  )!;
  const press = () => {
    toggle.click();
    flushSync();
  };
  const image = () => target.querySelector('img');
  const time = () => new URL(image()!.getAttribute('src')!, 'http://x').searchParams.get('t');
  const load = (event = 'load') => {
    image()!.dispatchEvent(new Event(event));
    flushSync();
  };
  return { target, toggle, press, image, time, load };
}

describe('Scopes', () => {
  it('asks for nothing until it is opened, then once the playhead has rested', () => {
    const { toggle, press, image } = open();
    wait(1000);
    expect(image()).toBeNull();
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    press();
    wait(299);
    expect(image()).toBeNull();
    wait(1);
    expect(image()!.alt).toBe('The waveform of the frame at 00:00:01:00');
  });

  it('asks once after a drag, not for every frame crossed', () => {
    const { press, time, load } = open();
    press();
    wait(300);
    load();
    for (const at of [1.5, 2, 2.5]) {
      session.playhead = at;
      flushSync();
      wait(100);
      expect(time()).toBe('1');
    }
    wait(200);
    expect(time()).toBe('2.5');
  });

  it('drops a late answer: what was passed over while one loaded is never shown', () => {
    const { press, time, load } = open();
    press();
    wait(300);
    session.playhead = 2;
    flushSync();
    wait(300);
    session.playhead = 3;
    flushSync();
    wait(300);
    expect(time()).toBe('1');
    load();
    expect(time()).toBe('3');
  });

  it('asks for nothing while the cut plays', () => {
    const { press, time, load } = open();
    press();
    wait(300);
    load();
    session.playing = true;
    session.playhead = 2;
    flushSync();
    wait(1000);
    expect(time()).toBe('1');
    session.playing = false;
    flushSync();
    wait(300);
    expect(time()).toBe('2');
  });

  it('switches between the four scopes', () => {
    const { target, press, image, load } = open();
    press();
    wait(300);
    load();
    const radios = [...target.querySelectorAll<HTMLButtonElement>('[role="radio"]')];
    expect(radios.map((r) => r.textContent!.trim())).toEqual([
      'Waveform',
      'Parade',
      'Vectorscope',
      'Histogram',
    ]);
    radios[2].click();
    flushSync();
    wait(300);
    expect(image()!.getAttribute('src')).toContain('kind=vectorscope');
  });

  it('says when a scope cannot be drawn, and tries again', () => {
    const { target, press, image, load } = open();
    press();
    wait(300);
    const first = image()!.getAttribute('src');
    load('error');
    expect(target.querySelector('[role="alert"]')!.textContent).toContain(
      'The scope could not be drawn.'
    );
    [...target.querySelectorAll('button')].find((b) => b.textContent!.includes('Retry'))!.click();
    flushSync();
    wait(300);
    expect(image()!.getAttribute('src')).not.toBe(first);
    expect(target.querySelector('[role="alert"]')).toBeNull();
  });

  it('asks afresh when opened again after closing mid-load', () => {
    const { press, image, time } = open();
    press();
    wait(300);
    press();
    expect(image()).toBeNull();
    session.playhead = 2;
    press();
    wait(300);
    expect(time()).toBe('2');
  });
});
