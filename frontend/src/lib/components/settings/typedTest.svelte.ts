// A test of what is typed on a settings card, before it is saved. The answer is shown only while the card still holds
// what was tested.
import { errorMessage } from '#lib/api/http.js';

export class TypedTest<R> {
  busy = $state(false);
  #last = $state.raw<{ of: string; result?: R; error?: string }>();

  async run(values: object, test: () => Promise<R>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.#last = undefined;
    const of = JSON.stringify(values);
    try {
      this.#last = { of, result: await test() };
    } catch (err) {
      this.#last = { of, error: errorMessage(err) };
    } finally {
      this.busy = false;
    }
  }

  /** What the test of exactly these values found. */
  found(values: object) {
    return this.#last?.of === JSON.stringify(values) ? this.#last : undefined;
  }
}
