/** Signing in and out. These start signed out, and each uses a session of its own. */
import { signIn } from './support/auth';
import { stack } from './support/env';
import { expect, test } from './support/test';

test.use({ storageState: { cookies: [], origins: [] } });

test(
  'a wrong password is refused, the right one signs in, and Sign out ends the session',
  { tag: '@alone' },
  async ({ page, monitor }) => {
    monitor.allow(/^http 401 POST \/auth\/login$/, 'the wrong password sent below');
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
  }
);

test('a signed-out visitor is sent to sign in, then to the page asked for', async ({ page }) => {
  await page.goto('/settings');
  await expect(page).toHaveURL(/\/login\?next=/);
  await page.getByLabel('Password').fill(stack.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page).toHaveURL(/\/settings$/);
});

test(
  'a read refused while the sign-out is being answered does not take the page away',
  { tag: '@alone' },
  async ({ page, monitor }) => {
    monitor.allow(
      /^http 401 GET \//,
      'the session has ended while its sign-out is held back below'
    );
    await signIn(page);
    let release!: () => void;
    const held = new Promise<void>((resolve) => (release = resolve));
    let ended!: () => void;
    const sessionEnded = new Promise<void>((resolve) => (ended = resolve));
    await page.route('**/auth/logout', async (route) => {
      const response = await route.fetch();
      ended();
      await held;
      await route.fulfill({ response });
    });

    const nav = page.getByRole('navigation', { name: 'Main' });
    await nav.getByRole('button', { name: 'Sign out' }).click();
    await sessionEnded;
    const refused = page.waitForResponse((response) => response.status() === 401);
    await nav.getByRole('link', { name: 'Settings' }).click();
    await refused;
    release();
    // The refused read would have gone to /login?next=%2Fsettings.
    await expect(page).toHaveURL(/\/login$/);
  }
);
