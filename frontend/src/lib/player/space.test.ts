// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { spaceIsTaken } from './space.js';

function element(html: string): Element {
  const host = document.createElement('div');
  host.innerHTML = html;
  return host.querySelector('[data-target]')!;
}

describe('spaceIsTaken', () => {
  it('leaves Space to a focused button, link or disclosure', () => {
    expect(spaceIsTaken(element('<button data-target></button>'))).toBe(true);
    expect(spaceIsTaken(element('<a href="/"><span data-target></span></a>'))).toBe(true);
  });

  it('keeps Space for play on a timeline clip and on anything else', () => {
    expect(spaceIsTaken(element('<button data-clip="c" data-target></button>'))).toBe(false);
    expect(spaceIsTaken(element('<div role="slider" data-target></div>'))).toBe(false);
    expect(spaceIsTaken(null)).toBe(false);
  });
});
