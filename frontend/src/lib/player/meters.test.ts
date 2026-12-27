import { describe, expect, it, vi } from 'vitest';
import { dbfs, levels, Meter } from './meters';

/** A sine whose peak sits at `db` dBFS, in whole cycles. */
function sine(db: number, length = 2048, cycles = 32): Float32Array {
  const amplitude = 10 ** (db / 20);
  return Float32Array.from(
    { length },
    (_, i) => amplitude * Math.sin((2 * Math.PI * cycles * i) / length)
  );
}

class Node {
  readonly to = new Set<unknown>();
  connect(target: unknown) {
    this.to.add(target);
    return target;
  }
  disconnect(target: unknown) {
    this.to.delete(target);
  }
}

function fakeContext(state: AudioContextState = 'running') {
  const sources: Node[] = [];
  const context = {
    state,
    destination: {},
    resume: vi.fn(async () => {}),
    createMediaElementSource: vi.fn(() => {
      const node = new Node();
      sources.push(node);
      return node;
    }),
    createGain: () => new Node(),
    createChannelSplitter: () => new Node(),
    createAnalyser: () =>
      Object.assign(new Node(), {
        fftSize: 0,
        getFloatTimeDomainData: (into: Float32Array) => into.set(sine(-12, into.length)),
      }),
  };
  return { context: context as unknown as AudioContext, sources, spy: context };
}

const element = () => ({}) as HTMLMediaElement;

describe('levels', () => {
  it('reads a -12 dB sine as a -12 dB peak and 3 dB less RMS', () => {
    const { peak, rms } = levels(sine(-12));
    expect(dbfs(peak)).toBeCloseTo(-12, 2);
    expect(dbfs(rms)).toBeCloseTo(-15.01, 2);
  });

  it('reads silence as minus infinity', () => {
    expect(dbfs(levels(new Float32Array(8)).peak)).toBe(-Infinity);
  });
});

describe('Meter', () => {
  it('reads both channels of what the element plays', async () => {
    const { context } = fakeContext();
    const meter = await Meter.for(element(), context);
    meter!.listen();
    const read = meter!.read();
    expect(read).toHaveLength(2);
    expect(dbfs(read[1].peak)).toBeCloseTo(-12, 1);
  });

  it('makes one source node per element and keeps it', async () => {
    const { context, spy } = fakeContext();
    const media = element();
    const [a, b] = await Promise.all([Meter.for(media, context), Meter.for(media, context)]);
    expect(a).toBe(b);
    expect(await Meter.for(media, context)).toBe(a);
    expect(spy.createMediaElementSource).toHaveBeenCalledTimes(1);
  });

  it('keeps the sound going to the speakers with the meters off', async () => {
    const { context, sources } = fakeContext();
    const meter = await Meter.for(element(), context);
    meter!.listen();
    meter!.listen();
    expect(sources[0].to.size).toBe(2);
    meter!.stop();
    expect([...sources[0].to]).toEqual([context.destination]);
  });

  it('leaves the element alone while the browser keeps the audio context asleep', async () => {
    const { context, spy } = fakeContext('suspended');
    expect(await Meter.for(element(), context)).toBeNull();
    expect(spy.createMediaElementSource).not.toHaveBeenCalled();
  });
});
