// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fakeMicrophone } from '#lib/test/fakeMicrophone.js';
import { Recorder } from './recorder.svelte';
import { voiceLevel } from './voiceLevel';

let mic: ReturnType<typeof fakeMicrophone>;
beforeEach(() => {
  vi.useFakeTimers();
  mic = fakeMicrophone();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);

describe('Recorder', () => {
  it('gives the recording and closes the microphone', async () => {
    const recorder = new Recorder();
    const sound = recorder.record();
    expect(recorder.state).toBe('opening');
    await pass(1000);
    expect(recorder.state).toBe('recording');
    expect(recorder.level).toBeGreaterThan(0);
    recorder.stop();
    const blob = await sound;
    expect(blob?.type).toBe('audio/webm;codecs=opus');
    expect(blob?.size).toBeGreaterThan(0);
    expect(mic.track.stop).toHaveBeenCalledOnce();
    expect(recorder.state).toBe('idle');
  });

  it('is not listening until the microphone sends sound, but waits no longer than 1.5 seconds', async () => {
    mic.silence();
    const recorder = new Recorder();
    void recorder.record();
    await pass(1000);
    expect(recorder.state).toBe('opening');
    await pass(600);
    expect(recorder.state).toBe('recording');
    recorder.stop(true);
  });

  it('keeps nothing of a discarded recording or a slip of the finger', async () => {
    const recorder = new Recorder();
    const discarded = recorder.record();
    await pass(1000);
    recorder.stop(true);
    expect(await discarded).toBeNull();
    const slip = recorder.record();
    await pass(200);
    recorder.stop();
    expect(await slip).toBeNull();
    expect(mic.track.stop).toHaveBeenCalledTimes(2);
  });

  it('closes a microphone that opens after it was stopped', async () => {
    let open = (_: unknown) => {};
    mic.getUserMedia.mockReturnValueOnce(new Promise((resolve) => (open = resolve)));
    const recorder = new Recorder();
    const sound = recorder.record();
    recorder.stop();
    expect(recorder.state).toBe('idle');
    const late = { stop: vi.fn() };
    open({ getTracks: () => [late] });
    expect(await sound).toBeNull();
    expect(late.stop).toHaveBeenCalledOnce();
  });

  it('ends by itself after five minutes and keeps what was said', async () => {
    const recorder = new Recorder();
    const sound = recorder.record();
    await pass(301_000);
    expect((await sound)?.size).toBeGreaterThan(0);
  });

  it('fails when the recording breaks off, with the microphone closed', async () => {
    const recorder = new Recorder();
    const sound = recorder.record();
    const failure = expect(sound).rejects.toThrow('recording failed');
    await pass(1000);
    mic.breakOff();
    await failure;
    expect(mic.track.stop).toHaveBeenCalledOnce();
    expect(recorder.state).toBe('idle');
  });
});

describe('voiceLevel', () => {
  it('is 0 for silence, 1 for clear speech and between them for a whisper', () => {
    expect(voiceLevel([0, 0])).toBe(0);
    expect(voiceLevel([0.5, -0.5])).toBe(1);
    expect(voiceLevel([0.02, -0.02])).toBeCloseTo(0.53, 1);
  });
});
