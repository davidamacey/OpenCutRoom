/**
 * Wraps a reload so a burst of events costs at most one more read: a call made while one runs waits for a single
 * follow-up, which starts after it and so sees the newest state.
 */
export function coalesce(run: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let again = false;
  async function loop() {
    do {
      again = false;
      await run();
    } while (again);
  }
  return () => {
    if (running) {
      again = true;
      return running;
    }
    running = loop().finally(() => (running = null));
    return running;
  };
}
