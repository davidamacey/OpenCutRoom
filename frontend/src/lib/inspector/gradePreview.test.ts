import { describe, expect, it, vi } from 'vitest';
import { LatestStill, type StillRequest } from './gradePreview.svelte';

/** A request whose picture arrives when the test says so. */
function asked(drawn: string, subject = 'a@5') {
  let finish!: (image: string) => void;
  let fail!: (e: Error) => void;
  let signal!: AbortSignal;
  const load = vi.fn((s: AbortSignal) => {
    signal = s;
    return new Promise<string>((resolve, reject) => {
      finish = resolve;
      fail = reject;
    });
  });
  return {
    request: { subject, drawn, load } satisfies StillRequest,
    load,
    finish: async (image: string) => {
      finish(image);
      await new Promise((r) => setTimeout(r));
    },
    fail: async (e: Error) => {
      fail(e);
      await new Promise((r) => setTimeout(r));
    },
    aborted: () => signal.aborted,
  };
}

describe('LatestStill', () => {
  it('draws one at a time, and then only the newest asked for', async () => {
    const still = new LatestStill();
    const [one, two, three] = [asked('1'), asked('2'), asked('3')];
    still.want(one.request);
    still.want(two.request);
    still.want(three.request);
    expect(two.load).not.toHaveBeenCalled();
    expect(three.load).not.toHaveBeenCalled();
    await one.finish('A');
    expect(still.image).toBe('A');
    expect(two.load).not.toHaveBeenCalled();
    expect(three.load).toHaveBeenCalled();
    await three.finish('C');
    expect(still.image).toBe('C');
    expect(still.loading).toBe(false);
  });

  it('asks nothing again for what it already asked for', async () => {
    const still = new LatestStill();
    const one = asked('1');
    still.want(one.request);
    still.want({ ...one.request });
    await one.finish('A');
    still.want({ ...one.request });
    expect(one.load).toHaveBeenCalledTimes(1);
  });

  it('drops the picture and the request of another frame', async () => {
    const still = new LatestStill();
    const one = asked('1');
    still.want(one.request);
    await one.finish('A');
    const two = asked('2');
    still.want(two.request);
    const other = asked('1', 'a@9');
    still.want(other.request);
    expect(two.aborted()).toBe(true);
    expect(still.image).toBeNull();
    await two.finish('late');
    expect(still.image).toBeNull();
    await other.finish('B');
    expect(still.image).toBe('B');
    still.want(null);
    expect(still.image).toBeNull();
  });

  it('says why the engine drew nothing, and tries the same again when asked', async () => {
    const still = new LatestStill();
    const one = asked('1');
    still.want(one.request);
    await one.fail(new Error('The clip has no picture.'));
    expect(still.error).toBe('The clip has no picture.');
    expect(still.loading).toBe(false);
    still.want({ ...one.request });
    expect(one.load).toHaveBeenCalledTimes(2);
    await one.finish('A');
    expect(still.error).toBeNull();
  });
});
