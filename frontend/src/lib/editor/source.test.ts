import { describe, expect, it, vi } from 'vitest';
import { SourceMonitorState } from './source.svelte.js';

describe('SourceMonitorState', () => {
  it('marks in and out on each file at the monitor time, dropping a mark the other one passes', () => {
    const source = new SourceMonitorState();
    source.time = 4;
    source.markIn('a');
    source.time = 9;
    source.markOut('a');
    expect(source.marksOf('a')).toEqual({ in: 4, out: 9 });
    expect(source.marksOf('b')).toEqual({});
    source.time = 12;
    source.markIn('a');
    expect(source.marksOf('a')).toEqual({ in: 12 });
    source.clearMarks('a');
    expect(source.marksOf('a')).toEqual({});
  });

  it('seeks through the monitor that registered, and not after it leaves', () => {
    const source = new SourceMonitorState();
    const seek = vi.fn();
    const off = source.onSeek(seek);
    source.seek(-3);
    expect(seek).toHaveBeenCalledWith(0);
    off();
    source.seek(2);
    expect(seek).toHaveBeenCalledTimes(1);
    expect(source.time).toBe(2);
  });

  it("marks at the element's own time, not the last time it reported while playing", () => {
    const source = new SourceMonitorState();
    source.time = 4;
    source.onSeek(vi.fn(), () => 4.2);
    source.markIn('a');
    expect(source.marksOf('a')).toEqual({ in: 4.2 });
    expect(source.time).toBe(4.2);
  });
});
