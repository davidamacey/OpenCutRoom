// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyTimeline, makeMediaClip, type Project } from '@scarlet/timeline';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { PlayerController } from './controller.svelte.js';
import { openVersionStream } from './stream.js';

vi.mock('./stream.js', () => ({ openVersionStream: vi.fn() }));

const stream = { seek: vi.fn(), sourceTime: vi.fn(() => 0), dispose: vi.fn() };
const open = vi.mocked(openVersionStream);

function setup(seconds: number) {
  const session = new EditorSession('project');
  session.project = { id: 'project', settings: { fps: 10 } } as Project;
  const timeline = emptyTimeline('project');
  if (seconds) timeline.tracks[0]!.clips = [makeMediaClip('media', 0, seconds, 0)];
  session.timeline = timeline;
  const video = document.createElement('video');
  video.play = vi.fn(() => Promise.resolve());
  video.pause = vi.fn();
  const player = new PlayerController(session);
  player.attach(video);
  return { session, video, player };
}

beforeEach(() => {
  vi.clearAllMocks();
  open.mockReturnValue(stream as unknown as ReturnType<typeof openVersionStream>);
});

describe('PlayerController', () => {
  it('opens no stream on an empty cut', () => {
    const { player } = setup(0);
    player.load();
    expect(open).not.toHaveBeenCalled();
  });

  it('opens at the playhead, held inside a cut that got shorter', () => {
    const { session, player } = setup(20);
    session.playhead = 45;
    player.load();
    expect(open.mock.calls[0]![1].start).toBeCloseTo(19.9);
    expect(session.playhead).toBeCloseTo(19.9);
  });

  it("moves the stream when anyone seeks the session, never past the cut's end", () => {
    const { player } = setup(20);
    player.load();
    player.seek(100);
    expect(stream.seek).toHaveBeenLastCalledWith(20);
  });

  it('steps by whole frames', () => {
    const { session, player } = setup(20);
    player.load();
    session.seek(1.04);
    player.step(1);
    expect(session.playhead).toBeCloseTo(1.1);
    player.step(-2);
    expect(session.playhead).toBeCloseTo(0.9);
  });

  it('plays faster on each L and stops on K', () => {
    const { video, player } = setup(20);
    player.load();
    player.press('l');
    player.press('l');
    expect(video.playbackRate).toBe(2);
    player.press('k');
    expect(video.pause).toHaveBeenCalled();
    expect(player.playing).toBe(false);
  });

  it('steps backwards on J until the start', () => {
    vi.useFakeTimers();
    const { session, player } = setup(20);
    player.load();
    session.seek(0.3);
    player.press('j');
    expect(player.playing).toBe(true);
    vi.advanceTimersByTime(200);
    expect(session.playhead).toBeCloseTo(0.1);
    vi.advanceTimersByTime(400);
    expect(session.playhead).toBe(0);
    expect(player.playing).toBe(false);
    vi.useRealTimers();
  });

  it('knows when the monitor has no frame of its own to show, so a still stands in', () => {
    const { video, player } = setup(20);
    player.load();
    let ready = 0;
    Object.defineProperty(video, 'readyState', { get: () => ready });
    expect(player.picture).toBe(false);
    ready = 2;
    video.dispatchEvent(new Event('loadeddata'));
    expect(player.picture).toBe(true);
    ready = 1;
    video.dispatchEvent(new Event('seeking'));
    expect(player.picture).toBe(false);
    ready = 4;
    video.dispatchEvent(new Event('seeked'));
    expect(player.picture).toBe(true);
  });

  it('says it is waiting from Play until the picture moves, and again on a stall', () => {
    const { video, player } = setup(20);
    player.load();
    let ready = 0;
    Object.defineProperty(video, 'readyState', { get: () => ready });
    // The mocked play() leaves jsdom's element paused; a real one is playing while it waits.
    Object.defineProperty(video, 'paused', { get: () => false });
    player.play();
    expect(player.waiting).toBe(true);
    ready = 4;
    video.dispatchEvent(new Event('playing'));
    expect(player.waiting).toBe(false);
    ready = 2;
    video.dispatchEvent(new Event('waiting'));
    expect(player.waiting).toBe(true);
    player.pause();
    expect(player.waiting).toBe(false);
  });
});
