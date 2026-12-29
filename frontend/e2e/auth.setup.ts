/** Signs in once for every test, and says which live specs this run leaves out. */
import { test as setup } from '@playwright/test';
import { signIn } from './support/auth';
import { AUTH_FILE, stack } from './support/env';

setup('sign in once for every test', async ({ page }) => {
  await signIn(page);
  await page.context().storageState({ path: AUTH_FILE });
  if (!stack.assistant) {
    console.log('not run: live-assistant*.spec.ts need a language model (E2E_ASSISTANT=1)');
  }
  if (!stack.hearth) console.log('not run: live-hearth.spec.ts needs Hearth (E2E_HEARTH=1)');
  if (!stack.library) {
    console.log('not run: live-library.spec.ts needs OpenProcessor (E2E_LIBRARY=1)');
  }
  if (!stack.speakers) {
    console.log('not run: live-narration.spec.ts needs OpenSpeakers (E2E_SPEAKERS=1)');
  }
  if (!stack.engine) {
    console.log('not run: live-engine.spec.ts needs the OpenTranscribe engine (E2E_ENGINE=1)');
  }
  if (!stack.separation) {
    console.log('not run: live-separation.spec.ts needs its separation model (E2E_SEPARATION=1)');
  }
});
