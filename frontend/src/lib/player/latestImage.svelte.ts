// A picture that follows a fast-changing address one load at a time: while one loads, the newest wanted waits and the
// ones it passed over are never asked for. Scrubbing asks the engine for one still per frame crossed otherwise, and
// each is a full render of the cut at that frame.

export class LatestImage {
  /** The address to put on the image now. */
  shown = $state<string | null>(null);
  #wanted: string | null = null;
  #loading = false;

  want(url: string | null): void {
    this.#wanted = url;
    if (!this.#loading || url === null) this.#show();
  }

  /** The image shown has loaded or failed. */
  settled(): void {
    this.#loading = false;
    if (this.#wanted !== this.shown) this.#show();
  }

  #show(): void {
    if (this.#wanted === this.shown) return;
    this.shown = this.#wanted;
    this.#loading = this.shown !== null;
  }
}
