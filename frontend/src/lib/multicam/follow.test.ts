// How one camera's muted picture is kept on the player's clock.
import { describe, expect, it, vi } from 'vitest';
import { follow, playingCameras, type Picture } from './follow';

function picture(state: Partial<Picture> = {}) {
  const made = {
    currentTime: 0,
    paused: true,
    seeking: false,
    playbackRate: 1,
    ...state,
    play: vi.fn(async () => void (made.paused = false)),
    pause: vi.fn(() => void (made.paused = true)),
  };
  return made;
}

const running = { playing: true, rate: 1 };
const stopped = { playing: false, rate: 1 };
const at = (time: number, speed = 1) => ({ time, speed });

describe('playingCameras', () => {
  const nine = ['c1', 'c2', 'c3', 'c4', 'c5', 'c6', 'c7', 'c8', 'c9'];

  it('plays four at once, the one on screen always among them', () => {
    expect([...playingCameras(nine, 'c7')].sort()).toEqual(['c1', 'c2', 'c3', 'c7']);
    expect([...playingCameras(nine, null)]).toEqual(['c1', 'c2', 'c3', 'c4']);
    expect([...playingCameras(['c1', 'c2'], 'other')]).toEqual(['c1', 'c2']);
  });
});

describe('follow', () => {
  it('starts a picture at the clock, at the speed of its clip and the player', () => {
    const video = picture();
    follow(video, at(10, 1.001), { playing: true, rate: 2 }, true, 30);
    expect(video.play).toHaveBeenCalledOnce();
    expect(video.currentTime).toBe(10);
    expect(video.playbackRate).toBeCloseTo(2.002);
  });

  it('leaves a running picture that is close, and seeks one that drifted', () => {
    const near = picture({ currentTime: 10.1, paused: false });
    follow(near, at(10), running, true, 30);
    expect(near.currentTime).toBe(10.1);
    const far = picture({ currentTime: 10.4, paused: false });
    follow(far, at(10), running, true, 30);
    expect(far.currentTime).toBe(10);
    expect(far.play).not.toHaveBeenCalled();
  });

  it('does not seek again while a seek is under way', () => {
    const video = picture({ currentTime: 3, paused: false, seeking: true });
    follow(video, at(10), running, true, 30);
    expect(video.currentTime).toBe(3);
  });

  it('shows the exact frame while the clock is stopped', () => {
    const video = picture({ currentTime: 10.05, paused: false });
    follow(video, at(10), stopped, true, 30);
    expect(video.pause).toHaveBeenCalledOnce();
    expect(video.currentTime).toBe(10);
  });

  it('moves a picture outside the four on once a second, without playing it', () => {
    const video = picture({ currentTime: 10 });
    follow(video, at(10.9), running, false, 30);
    expect(video.currentTime).toBe(10);
    follow(video, at(11.1), running, false, 30);
    expect(video.currentTime).toBe(11.1);
    expect(video.play).not.toHaveBeenCalled();
  });

  it('only seeks in reverse, and for a held or reversed clip', () => {
    for (const [shot, clock] of [
      [at(5), { playing: true, rate: -1 }],
      [at(5, 0), running],
    ] as const) {
      const video = picture({ currentTime: 8 });
      follow(video, shot, clock, true, 30);
      expect(video.play).not.toHaveBeenCalled();
      expect(video.currentTime).toBe(5);
    }
  });

  it('stops where the camera has no picture', () => {
    const video = picture({ currentTime: 8, paused: false });
    follow(video, null, running, true, 30);
    expect(video.pause).toHaveBeenCalledOnce();
    expect(video.currentTime).toBe(8);
  });
});
