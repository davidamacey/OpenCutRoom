// What the stack under test was started with. scripts/e2e.sh sets all of it.
import { fileURLToPath } from 'node:url';

export const stack = {
  password: process.env.E2E_PASSWORD ?? '',
  /** A language model is set up, so the assistant answers. */
  assistant: process.env.E2E_ASSISTANT === '1',
  /** Hearth is set up, so generation works. */
  hearth: process.env.E2E_HEARTH === '1',
  /** OpenProcessor is set up, with memories in its library. */
  library: process.env.E2E_LIBRARY === '1',
  /** The image's own transcriber; its first run downloads the Whisper model. */
  transcript: process.env.E2E_TRANSCRIPT === '1',
  /** OpenSpeakers is set up, with Kokoro ready. */
  speakers: process.env.E2E_SPEAKERS === '1',
  /** The OpenTranscribe engine is set up, with its models. */
  engine: process.env.E2E_ENGINE === '1',
  /** That engine has a separation model, whose licence was accepted. */
  separation: process.env.E2E_SEPARATION === '1',
};

/** The signed-in browser state every test starts from (auth.setup.ts writes it). */
export const AUTH_FILE = fileURLToPath(new URL('../.artifacts/auth.json', import.meta.url));

/** A file in e2e/fixtures. scripts/e2e.sh also puts them in the stack's media folder. */
export const fixture = (name: string): string =>
  fileURLToPath(new URL(`../fixtures/${name}`, import.meta.url));
