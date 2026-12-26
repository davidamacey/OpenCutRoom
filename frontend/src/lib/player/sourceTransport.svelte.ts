// The source monitor's transport: the same keys as the programme player (Space, J/K/L, arrows, Home, End), on the
// file's own media element.
import type { PlayerCommand } from '#lib/player/keys.js';
import { shuttle, STOPPED, type Shuttle } from '#lib/player/shuttle.js';

/** How often reverse play steps back. A media element can't play backwards. */
const REVERSE_STEP_MS = 200;

export class SourceTransport {
  shuttle = $state<Shuttle>(STOPPED);
  #reverse: ReturnType<typeof setInterval> | undefined;

  constructor(
    private readonly media: HTMLMediaElement,
    private readonly fps: number
  ) {}

  /** Follow the element when it stops by itself (end of file, its own controls); returns the detach function. */
  attach(): () => void {
    const halted = () => {
      // In reverse the element is paused on purpose; `ended` or a `pause` from before a new play() is stale.
      if (this.#reverse !== undefined || !this.media.paused) return;
      this.shuttle = STOPPED;
      this.media.playbackRate = 1;
    };
    this.media.addEventListener('pause', halted);
    this.media.addEventListener('ended', halted);
    return () => {
      this.media.removeEventListener('pause', halted);
      this.media.removeEventListener('ended', halted);
    };
  }

  /** What the monitor shows beside the picture while shuttling, empty at normal play. */
  get rateLabel(): string {
    const { direction, rate } = this.shuttle;
    if (direction < 0) return `Reverse ${rate}x`;
    return direction > 0 && rate > 1 ? `${rate}x` : '';
  }

  command(command: PlayerCommand): void {
    const media = this.media;
    switch (command) {
      case 'toggle':
        return media.paused && this.shuttle.direction === 0 ? this.#forward(STOPPED) : this.stop();
      case 'j':
      case 'k':
      case 'l': {
        const next = shuttle(this.shuttle, command);
        if (next.direction === 0) return this.stop();
        return next.direction > 0 ? this.#forward(this.shuttle) : this.#backward(next);
      }
      case 'frameBack':
      case 'frameForward':
        this.stop();
        return this.#seek(
          (Math.round(media.currentTime * this.fps) + (command === 'frameBack' ? -1 : 1)) / this.fps
        );
      case 'secondBack':
      case 'secondForward':
        return this.#seek(media.currentTime + (command === 'secondBack' ? -1 : 1));
      case 'start':
        return this.#seek(0);
      case 'end':
        return this.#seek(this.#length());
    }
  }

  stop(): void {
    clearInterval(this.#reverse);
    this.#reverse = undefined;
    this.shuttle = STOPPED;
    this.media.pause();
    this.media.playbackRate = 1;
  }

  #forward(current: Shuttle): void {
    clearInterval(this.#reverse);
    this.#reverse = undefined;
    this.shuttle = shuttle(current, 'l');
    this.media.playbackRate = this.shuttle.rate;
    void this.media.play().catch(() => (this.shuttle = STOPPED));
  }

  #backward(next: Shuttle): void {
    this.stop();
    this.shuttle = next;
    this.#reverse = setInterval(() => {
      const time = this.media.currentTime - (REVERSE_STEP_MS / 1000) * next.rate;
      this.#seek(time);
      if (time <= 0) this.stop();
    }, REVERSE_STEP_MS);
  }

  #length(): number {
    return Number.isFinite(this.media.duration) ? this.media.duration : 0;
  }

  #seek(time: number): void {
    this.media.currentTime = Math.max(0, Math.min(this.#length(), time));
  }
}
