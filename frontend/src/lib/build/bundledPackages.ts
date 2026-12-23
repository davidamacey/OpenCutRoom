/**
 * A Vite plugin that lists the npm packages whose code or files end up in the client build, as `name@version` lines.
 * `scripts/licenses/third_party.sh npm` reads the list, so the page's third-party notices name exactly what ships,
 * including runtime code from development dependencies (Svelte, SvelteKit) that `npm ls --omit=dev` would miss.
 * Uses the bundle's own record of its inputs (chunk `moduleIds`, asset `originalFileNames`):
 * https://rollupjs.org/plugin-development/#generatebundle
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Plugin } from 'vite';

const MARK = '/node_modules/';

/** The folder of the package a bundled file comes from, or null for our own files and virtual modules. */
export function packageDir(file: string): string | null {
  const path = file.replace(/^\0/, '').split('?')[0].replaceAll('\\', '/');
  const at = path.lastIndexOf(MARK);
  if (at < 0) return null;
  const parts = path.slice(at + MARK.length).split('/');
  const name = parts.slice(0, parts[0].startsWith('@') ? 2 : 1);
  if (name.some((part) => !part) || name.length < (parts[0].startsWith('@') ? 2 : 1)) return null;
  return path.slice(0, at + MARK.length) + name.join('/');
}

type Output = { type: 'chunk'; moduleIds: string[] } | { type: 'asset'; originalFileNames?: string[] };

/** Every package the outputs draw on, as sorted `name@version`. Throws when a package's manifest is unreadable. */
export function collectPackages(outputs: Iterable<Output>): string[] {
  const dirs = new Set<string>();
  for (const output of outputs) {
    const files = output.type === 'chunk' ? output.moduleIds : (output.originalFileNames ?? []);
    for (const file of files) {
      const dir = packageDir(file);
      if (dir) dirs.add(dir);
    }
  }
  const names = new Set<string>();
  for (const dir of dirs) {
    let manifest: { name?: string; version?: string };
    try {
      manifest = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    } catch (cause) {
      throw new Error(`bundled package without a readable package.json: ${dir}`, { cause });
    }
    if (!manifest.name || !manifest.version) throw new Error(`no name or version in ${dir}/package.json`);
    names.add(`${manifest.name}@${manifest.version}`);
  }
  return [...names].sort();
}

/** Writes the client build's package list to `out` (a path outside the served `build/`). */
export function bundledPackages(out: string): Plugin {
  return {
    name: 'opencutroom:bundled-packages',
    apply: 'build',
    generateBundle(_options, bundle) {
      // The server build of this single-page app is not shipped.
      if ((this as { environment?: { name: string } }).environment?.name !== 'client') return;
      const list = collectPackages(Object.values(bundle) as Output[]);
      mkdirSync(dirname(out), { recursive: true });
      writeFileSync(out, list.map((line) => `${line}\n`).join(''));
    },
  };
}
