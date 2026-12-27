/**
 * With OpenSpeakers (E2E_SPEAKERS=1), which has Kokoro ready: a line is spoken in one of its built-in voices, kept, and
 * is on the timeline as sound.
 */
import { openEditor, panel, toolButton } from './support/editor';
import { expect, test } from './support/test';

// Loading the model may come first.
const SPEAK_MS = 5 * 60_000;

test('a line is narrated in a built-in voice and kept in the cut', async ({ page, project }) => {
  test.setTimeout(SPEAK_MS + 60_000);
  await openEditor(page, project);
  await toolButton(page, 'Narration').click();
  const dialog = page.getByRole('dialog', { name: 'Narrate' });
  await dialog.getByRole('textbox', { name: /^Text/ }).fill('Summer at the lake.');

  const voices = dialog.getByRole('combobox', { name: /^Voice/ });
  const builtIn = voices
    .locator('optgroup[label*="Kokoro" i] option')
    .filter({ hasNotText: 'saved' })
    .first();
  await expect(builtIn, 'OpenSpeakers needs Kokoro ready').toBeAttached();
  await voices.selectOption((await builtIn.getAttribute('value')) ?? '');
  await expect(dialog.getByText('Apache-2.0')).toBeVisible();

  await dialog.getByRole('button', { name: /^Add at/ }).click();
  await dialog.getByRole('button', { name: 'Open Review' }).click({ timeout: SPEAK_MS });
  await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).click();

  await expect
    .poll(
      async () =>
        (await project.timeline()).tracks.find((t) => t.name === 'Narration')?.clips.length
    )
    .toBe(1);
  const clip = await project.clip('Narration');
  const spoken = (await project.media()).find((m) => m.id === clip.mediaId);
  expect(spoken?.hasAudio).toBe(true);
  expect(spoken?.duration ?? 0).toBeGreaterThan(0.5);
});
