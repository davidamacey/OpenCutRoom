// The source monitor's clock: the time in the open file's own seconds. The monitor registers how to seek its element;
// the transcript (and anyone else) calls `seek`, as the programme player does through the session.
export class SourceMonitorState {
  /** Seconds into the file shown in the source monitor. */
  time = $state(0);

  #seekHandler: ((time: number) => void) | null = null;

  onSeek(handler: (time: number) => void): () => void {
    this.#seekHandler = handler;
    return () => {
      if (this.#seekHandler === handler) this.#seekHandler = null;
    };
  }

  seek(time: number): void {
    this.time = Math.max(0, time);
    this.#seekHandler?.(this.time);
  }
}
