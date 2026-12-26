// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SourceTransport } from './sourceTransport.svelte.js';

function setup(duration = 10) {
  const media = document.createElement('video');
  let paused = true;
  Object.defineProperty(media, 'duration', { get: () => duration });
  Object.defineProperty(media, 'paused', { get: () => paused });
  media.play = vi.fn(() => {
    paused = false;
    return Promise.resolve();
  });
  media.pause = vi.fn(() => {
    paused = true;
  });
  const transport = new SourceTransport(media, 25);
  const detach = transport.attach();
  /** The element stops by itself: the file ran out, or its own controls were pressed. */
  const halt = (event: 'pause' | 'ended') => {
    paused = true;
    media.dispatchEvent(new Event(event));
  };
  return { media, transport, detach, halt };
}

afterEach(() => vi.useRealTimers());

describe('SourceTransport', () => {
  it('plays and pauses on Space', () => {
    const { media, transport } = setup();
    transport.command('toggle');
    expect(media.play).toHaveBeenCalled();
    transport.command('toggle');
    expect(media.pause).toHaveBeenCalled();
  });

  it('shuttles forward faster on each L and stops on K', () => {
    const { media, transport } = setup();
    transport.command('l');
    transport.command('l');
    expect(media.playbackRate).toBe(2);
    expect(transport.rateLabel).toBe('2x');
    transport.command('k');
    expect(media.pause).toHaveBeenCalled();
    expect(transport.rateLabel).toBe('');
  });

  it('plays backwards on J by stepping, and stops at the start', () => {
    vi.useFakeTimers();
    const { media, transport } = setup();
    media.currentTime = 0.5;
    transport.command('j');
    expect(transport.rateLabel).toBe('Reverse 1x');
    vi.advanceTimersByTime(200);
    expect(media.currentTime).toBeCloseTo(0.3);
    vi.advanceTimersByTime(600);
    expect(media.currentTime).toBe(0);
    expect(transport.rateLabel).toBe('');
  });

  it('steps by frames and seconds, and goes to either end, inside the file', () => {
    const { media, transport } = setup(10);
    media.currentTime = 1;
    transport.command('frameForward');
    expect(media.currentTime).toBeCloseTo(1.04);
    transport.command('secondBack');
    expect(media.currentTime).toBeCloseTo(0.04);
    transport.command('secondBack');
    expect(media.currentTime).toBe(0);
    transport.command('end');
    expect(media.currentTime).toBe(10);
    transport.command('start');
    expect(media.currentTime).toBe(0);
  });

  it.each(['ended', 'pause'] as const)('starts afresh after the element reports %s', (event) => {
    const { media, transport, halt } = setup();
    transport.command('l');
    transport.command('l');
    halt(event);
    expect(transport.rateLabel).toBe('');
    expect(media.playbackRate).toBe(1);
    transport.command('toggle');
    expect(media.play).toHaveBeenCalledTimes(3);
    halt(event);
    transport.command('l');
    expect(media.playbackRate).toBe(1);
  });

  it('keeps reversing when its own pause is reported late', () => {
    vi.useFakeTimers();
    const { media, transport, halt } = setup();
    media.currentTime = 5;
    transport.command('j');
    halt('pause');
    expect(transport.rateLabel).toBe('Reverse 1x');
    transport.stop();
  });

  it('stops listening once detached', () => {
    const { transport, detach, halt } = setup();
    transport.command('l');
    transport.command('l');
    detach();
    halt('pause');
    expect(transport.rateLabel).toBe('2x');
  });
});
