/** Signing in and out. These start signed out, and each uses a session of its own. */
import { stack } from './support/env';
import { expect, test } from './support/test';

test.use({ storageState: { cookies: [], origins: [] } });

// The login page leaves as soon as the answer's status arrives, and Chromium can then report the finished request as
// aborted. That the sign-in worked is asserted by the page it lands on.
const SIGN_IN_LEFT = /^requestfailed fetch POST \/auth\/login net::ERR_ABORTED$/;
const SIGN_IN_LEFT_REASON = 'the page navigates away from the answered sign-in';

test('a wrong password is refused, the right one signs in, and Sign out ends the session', async ({
  page,
  monitor,
}) => {
  monitor.allow(/^http 401 POST \/auth\/login$/, 'the wrong password sent below');
  monitor.allow(SIGN_IN_LEFT, SIGN_IN_LEFT_REASON);
  await page.goto('/login');
  await expect(page.getByRole('navigation', { name: 'Main' })).toHaveCount(0);
  const password = page.getByLabel('Password');
  const signInButton = page.getByRole('button', { name: 'Sign in' });
  await expect(signInButton).toBeDisabled();

  await password.fill(`${stack.password}-wrong`);
  await signInButton.click();
  await expect(page.getByRole('alert')).toHaveText('Wrong password.');
  await expect(page).toHaveURL(/\/login$/);

  await password.fill(stack.password);
  await expect(page.getByRole('alert')).toHaveText('');
  await signInButton.click();
  await expect(page.getByRole('heading', { level: 1, name: 'Projects' })).toBeVisible();

  await page
    .getByRole('navigation', { name: 'Main' })
    .getByRole('button', { name: 'Sign out' })
    .click();
  await expect(page).toHaveURL(/\/login/);
  await page.goto('/');
  await expect(page).toHaveURL(/\/login/);
});

test('a signed-out visitor is sent to sign in, then to the page asked for', async ({
  page,
  monitor,
}) => {
  monitor.allow(SIGN_IN_LEFT, SIGN_IN_LEFT_REASON);
  await page.goto('/settings');
  await expect(page).toHaveURL(/\/login\?next=/);
  await page.getByLabel('Password').fill(stack.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page).toHaveURL(/\/settings$/);
});
