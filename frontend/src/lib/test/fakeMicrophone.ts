// A microphone and `MediaRecorder` for jsdom, which has neither. `speak` and `silence` say what the meter reads.
import { vi } from 'vitest';

export function fakeMicrophone() {
  const track = { stop: vi.fn() };
  const stream = { getTracks: () => [track] };
  const getUserMedia = vi.fn(async (_: MediaStreamConstraints): Promise<unknown> => stream);
  let loudness = 0.1;

  class FakeRecorder {
    state = 'inactive';
    mimeType = 'audio/webm;codecs=opus';
    ondataavailable: ((e: { data: Blob }) => void) | null = null;
    onstop: (() => void) | null = null;
    onerror: (() => void) | null = null;
    static last: FakeRecorder | undefined;
    constructor() {
      FakeRecorder.last = this;
    }
    start() {
      this.state = 'recording';
    }
    stop() {
      this.state = 'inactive';
      this.ondataavailable?.({ data: new Blob(['sound']) });
      this.onstop?.();
    }
  }
  class FakeAudioContext {
    createAnalyser = () => ({
      fftSize: 0,
      getFloatTimeDomainData: (into: Float32Array) => into.fill(loudness),
    });
    createMediaStreamSource = () => ({ connect: () => undefined });
    resume = async () => undefined;
    close = async () => undefined;
  }

  vi.stubGlobal('isSecureContext', true);
  vi.stubGlobal('MediaRecorder', FakeRecorder);
  vi.stubGlobal('AudioContext', FakeAudioContext);
  Object.defineProperty(navigator, 'mediaDevices', {
    configurable: true,
    value: { getUserMedia },
  });
  return {
    track,
    getUserMedia,
    silence: () => (loudness = 0),
    speak: () => (loudness = 0.1),
    breakOff: () => FakeRecorder.last?.onerror?.(),
  };
}
