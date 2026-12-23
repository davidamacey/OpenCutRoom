// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { media } from '#lib/timeline/testFixtures.js';
import { WaveformLoader } from '#lib/timeline/waveforms.js';
import { mountUi } from '#lib/test/mountUi.js';
import { reactive } from '#lib/test/watch.svelte.js';
import Waveform from './Waveform.svelte';

describe('Waveform', () => {
  it('asks for no peaks again when its clip only moves, as in a drag or after a save', () => {
    // jsdom has no canvas drawing; the peaks are what is counted.
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    const fetch = vi.fn().mockResolvedValue({ peaks: [0.5] });
    const loader = new WaveformLoader(fetch);
    const load = vi.spyOn(loader, 'load');
    const props = reactive({
      clip: media('a', 0, 0, 8),
      duration: 20,
      pps: 50,
      from: 0,
      to: 60,
      loader,
    });
    const el = mountUi(Waveform as never, props);
    const tiles = el.querySelectorAll('canvas').length;
    expect(tiles).toBeGreaterThan(0);
    expect(load).toHaveBeenCalledTimes(tiles);

    props.clip = media('a', 3, 0, 8);
    flushSync();
    expect(el.querySelectorAll('canvas')).toHaveLength(tiles);
    expect(load).toHaveBeenCalledTimes(tiles);
  });
});
