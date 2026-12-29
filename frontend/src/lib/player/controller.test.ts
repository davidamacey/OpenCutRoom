// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  applyOps,
  emptyTimeline,
  makeMediaClip,
  planPlaybackSegments,
  splitClip,
  type MediaClip,
  type Project,
  type Timeline,
} from '@scarlet/timeline';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { makeOps } from '#lib/timeline/compound.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { PlayerController } from './controller.svelte.js';
import { openVersionStream } from './stream.js';

vi.mock('./stream.js', () => ({ openVersionStream: vi.fn(), versionLoader: vi.fn(() => vi.fn()) }));

let shift = 0;
let ranges: ReturnType<typeof planPlaybackSegments> = [];
const stream = {
  seek: vi.fn(),
  sourceTime: vi.fn(() => 0),
  dispose: vi.fn(),
  update: vi.fn(),
  canLiveUpdate: vi.fn(() => true),
  clockShift: vi.fn(() => shift),
  currentRanges: vi.fn(() => ranges),
  isCurrentReady: vi.fn(() => true),
};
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
  shift = 0;
  ranges = [];
  stream.canLiveUpdate.mockReturnValue(true);
  stream.sourceTime.mockReturnValue(0);
  open.mockReturnValue(stream as unknown as ReturnType<typeof openVersionStream>);
});

describe('PlayerController', () => {
  it('plays the inside of a compound clip opened, and the video again where it was left', () => {
    const { session, player } = setup(0);
    const cut = timeline([track('v1', 'video', [media('a', 30, 0, 4), media('b', 40, 0, 4)])]);
    const { ops, clipId } = makeOps(cut, ['a']);
    session.timeline = applyOps(cut, ops);
    session.playhead = 31;
    player.load();
    session.openCompound(clipId);
    const played = () => open.mock.lastCall![1];
    expect(played().timeline.version).toMatch(/~compound_/);
    expect(played().start).toBeCloseTo(1);
    // Past the end of what is inside, on the video's own clock.
    session.seekVideo(41);
    expect(played().timeline).toBe(session.timeline);
    expect(played().start).toBeCloseTo(41);
    expect(stream.seek).not.toHaveBeenCalled();
    expect(stream.update).not.toHaveBeenCalled();
  });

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

const SETTINGS = { fps: 25, width: 1920, height: 1080, sampleRate: 48000 } as Project['settings'];

/** Two 20 s shots, playing at `at`. */
function playing(at: number) {
  const session = new EditorSession('project');
  session.project = {
    id: 'project',
    branch: 'main',
    settings: SETTINGS,
    media: [],
  } as unknown as Project;
  const timeline = emptyTimeline('project');
  timeline.version = 'v1';
  timeline.tracks[0]!.clips = [makeMediaClip('a', 0, 20, 0), makeMediaClip('b', 0, 20, 20)];
  session.timeline = timeline;
  session.playhead = at;
  const video = document.createElement('video');
  let paused = false;
  Object.defineProperty(video, 'paused', { get: () => paused });
  video.play = vi.fn(() => {
    paused = false;
    return Promise.resolve();
  });
  video.pause = vi.fn(() => {
    paused = true;
    video.dispatchEvent(new Event('pause'));
  });
  const player = new PlayerController(session);
  player.attach(video);
  player.refresh();
  ranges = planPlaybackSegments({ settings: SETTINGS }, timeline);
  stream.sourceTime.mockReturnValue(at);
  player.play();
  video.dispatchEvent(new Event('play'));
  return { session, video, player };
}

/** The next version of the session's cut, changed by `edit`. */
function edit(session: EditorSession, change: (clips: MediaClip[]) => void, version = 'v2'): void {
  const next = JSON.parse(JSON.stringify(session.timeline)) as Timeline;
  next.version = version;
  change(next.tracks[0]!.clips as MediaClip[]);
  session.timeline = next;
}

describe('PlayerController: edits while it plays', () => {
  it('patches the running stream for an edit away from the playhead, and plays on', () => {
    const { session, video, player } = playing(3);
    edit(session, (clips) => (clips[1]!.sourceOut = 15));
    player.refresh();
    expect(open).toHaveBeenCalledTimes(1);
    expect(stream.dispose).not.toHaveBeenCalled();
    expect(stream.update).toHaveBeenCalledTimes(1);
    const [nextRanges, , opts] = stream.update.mock.calls[0]!;
    expect(nextRanges.at(-1).end).toBeCloseTo(35);
    expect(opts).toMatchObject({ delta: 0, currentNewIndex: 0 });
    expect(player.duration).toBeCloseTo(35);
    expect(player.playing).toBe(true);
    expect(video.pause).not.toHaveBeenCalled();
  });

  it('plays straight through a blade at the playhead', () => {
    const { session, player } = playing(3.2);
    edit(session, (clips) => {
      const [left, right] = splitClip(clips[0]!, 3.2, 'cut');
      clips.splice(0, 1, left as MediaClip, right as MediaClip);
    });
    player.refresh();
    expect(open).toHaveBeenCalledTimes(1);
    expect(stream.update).toHaveBeenCalledTimes(1);
  });

  it('plays from a place sought while paused, not the old one, while it still renders', () => {
    const { session, video, player } = playing(3);
    player.pause();
    video.currentTime = 3;
    shift = 2;
    session.seek(30);
    // The stream reports the sought time, and leaves the element where it was until that stretch is in.
    stream.sourceTime.mockReturnValue(30);
    player.play();
    expect(video.currentTime).toBeCloseTo(28);
  });

  it('stops playing the old place at once when the playhead moves during playback', () => {
    const { session, video } = playing(3);
    video.currentTime = 3;
    session.seek(30);
    expect(video.currentTime).toBeCloseTo(30);
  });

  it('does nothing when the version is the one already playing', () => {
    const { player } = playing(3);
    player.refresh();
    expect(open).toHaveBeenCalledTimes(1);
    expect(stream.update).not.toHaveBeenCalled();
  });

  it('reopens at the playhead and plays on when the edit removes the picture under it', () => {
    const { session, video, player } = playing(3);
    edit(session, (clips) => clips.splice(0, 1));
    player.refresh();
    expect(stream.update).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledTimes(2);
    expect(video.play).toHaveBeenCalledTimes(2);
  });

  it('reopens when the stream cannot take an update', () => {
    const { session, player } = playing(3);
    stream.canLiveUpdate.mockReturnValue(false);
    edit(session, (clips) => (clips[1]!.sourceOut = 15));
    player.refresh();
    expect(stream.update).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledTimes(2);
  });

  it('reopens on a switch of mix or format, even mid-play', () => {
    const { session, player } = playing(3);
    session.project = { ...session.project!, branch: 'square' } as Project;
    player.refresh();
    expect(open).toHaveBeenCalledTimes(2);
    session.project = {
      ...session.project,
      settings: { ...SETTINGS, width: 1080 },
    } as Project;
    player.refresh();
    expect(open).toHaveBeenCalledTimes(3);
    expect(stream.update).not.toHaveBeenCalled();
  });

  it('reopens an edit made while paused, as before', () => {
    const { session, player } = playing(3);
    player.pause();
    edit(session, (clips) => (clips[1]!.sourceOut = 15));
    player.refresh();
    expect(stream.update).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledTimes(2);
  });

  it('after an edit behind the playhead, reopens a clean stream on pause and on a seek back past it', async () => {
    const { session, player } = playing(12);
    edit(session, (clips) => {
      clips[0]!.sourceIn = 1;
      clips[1]!.timelineIn = 19;
    });
    player.refresh();
    expect(stream.update).toHaveBeenCalledTimes(1);
    expect(stream.update.mock.calls[0]![2].delta).toBeCloseTo(-1);
    shift = -1;
    // A seek still inside the shifted stretch needs a clean clock too.
    player.seek(14);
    expect(open).toHaveBeenCalledTimes(2);
    expect(stream.seek).not.toHaveBeenCalled();
    expect(session.playhead).toBe(14);
  });

  it('reopens on pause after a live edit that shifted the clock', async () => {
    const { session, player } = playing(12);
    edit(session, (clips) => {
      clips[0]!.sourceIn = 1;
      clips[1]!.timelineIn = 19;
    });
    player.refresh();
    shift = -1;
    player.pause();
    await Promise.resolve();
    expect(open).toHaveBeenCalledTimes(2);
  });

  it('keeps the stream on a seek after a clean live edit', () => {
    const { session, player } = playing(3);
    edit(session, (clips) => (clips[1]!.sourceOut = 15));
    player.refresh();
    player.seek(8);
    expect(open).toHaveBeenCalledTimes(1);
    expect(stream.seek).toHaveBeenLastCalledWith(8);
  });

  it('keeps playing backwards when a new version arrives during J', () => {
    vi.useFakeTimers();
    const { session, video, player } = playing(12);
    player.press('j');
    edit(session, (clips) => (clips[1]!.sourceOut = 15));
    player.refresh();
    expect(open).toHaveBeenCalledTimes(2);
    expect(video.play).toHaveBeenCalledTimes(1);
    expect(player.shuttle.direction).toBe(-1);
    expect(player.playing).toBe(true);
    const at = session.playhead;
    vi.advanceTimersByTime(200);
    expect(session.playhead).toBeCloseTo(at - 0.2);
    vi.useRealTimers();
  });

  it('keeps playing backwards when J steps into a stream that a live edit left stale', () => {
    vi.useFakeTimers();
    const { session, video, player } = playing(12);
    edit(session, (clips) => {
      clips[0]!.sourceIn = 1;
      clips[1]!.timelineIn = 19;
    });
    player.refresh();
    shift = -1;
    player.press('j');
    vi.advanceTimersByTime(200);
    expect(video.play).toHaveBeenCalledTimes(1);
    expect(player.shuttle.direction).toBe(-1);
    vi.advanceTimersByTime(200);
    expect(session.playhead).toBeCloseTo(11.6);
    player.dispose();
    vi.useRealTimers();
  });
});
