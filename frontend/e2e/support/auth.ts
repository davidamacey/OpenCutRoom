import type { Page } from '@playwright/test';
import { stack } from './env';

export async function signIn(page: Page): Promise<void> {
  if (!stack.password) throw new Error('E2E_PASSWORD is not set (scripts/e2e.sh sets it)');
  await page.goto('/login');
  await page.getByLabel('Password').fill(stack.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.waitForURL((url) => url.pathname === '/');
}
