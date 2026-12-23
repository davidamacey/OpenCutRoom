/**
 * Every page link in the source goes to a route that exists: a link to a missing page is a 404 the user meets.
 * `{...}` in a link stands for a route parameter (`[id]`).
 */
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const SRC = fileURLToPath(new URL('..', import.meta.url));
const files = readdirSync(SRC, { recursive: true, encoding: 'utf-8' }).filter(
  (f) => f.endsWith('.svelte') || (f.endsWith('.ts') && !f.endsWith('.test.ts'))
);

/** Routes as patterns, from the folders that hold a `+page.svelte`. */
const ROUTES = files
  .filter((f) => f.startsWith('routes/') && f.endsWith('+page.svelte'))
  .map((f) => `/${f.slice('routes/'.length, -'+page.svelte'.length)}`.replace(/\/$/, '') || '/')
  .map((route) => new RegExp(`^${route.replace(/\[[^\]]+\]/g, '[^/]+')}$`));

/** Pages another lane adds; listed until it merges, then removed. */
const ARRIVING = ['/p/{id}/export'];

function links(): { file: string; href: string }[] {
  return files.flatMap((file) =>
    [...readFileSync(`${SRC}/${file}`, 'utf-8').matchAll(/href(?:="|: ')(\/[^"'#?]*)/g)].map(
      ([, href]) => ({
        file,
        href: href!.replace(/\{[^}]+\}/g, '{id}'),
      })
    )
  );
}

describe('page links', () => {
  it('finds the routes and the links', () => {
    expect(ROUTES.length).toBeGreaterThan(2);
    expect(links().length).toBeGreaterThan(3);
  });

  it('go to routes that exist', () => {
    const broken = links().filter(
      ({ href }) =>
        !ARRIVING.includes(href) &&
        !ROUTES.some((route) => route.test(href.replace(/\{id\}/g, 'x')))
    );
    expect(broken).toEqual([]);
  });
});
