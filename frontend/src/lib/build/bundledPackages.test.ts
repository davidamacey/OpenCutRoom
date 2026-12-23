import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { bundledPackages, collectPackages, packageDir } from './bundledPackages.js';

describe('packageDir', () => {
  it('finds the package a bundled file belongs to', () => {
    expect(packageDir('/app/node_modules/svelte/src/internal/client/index.js')).toBe(
      '/app/node_modules/svelte',
    );
    expect(packageDir('/app/node_modules/@lucide/svelte/dist/icons/x.svelte?svelte&type=style')).toBe(
      '/app/node_modules/@lucide/svelte',
    );
  });

  it('takes the innermost package of a nested or pnpm path, on any platform', () => {
    expect(
      packageDir('C:\\app\\node_modules\\.pnpm\\clsx@2.1.1\\node_modules\\clsx\\dist\\clsx.mjs'),
    ).toBe('C:/app/node_modules/.pnpm/clsx@2.1.1/node_modules/clsx');
    expect(packageDir('\0/app/node_modules/kit/node_modules/devalue/index.js')).toBe(
      '/app/node_modules/kit/node_modules/devalue',
    );
  });

  it('leaves out our own files and virtual modules', () => {
    expect(packageDir('/app/src/routes/+page.svelte')).toBeNull();
    expect(packageDir('\0virtual:entry')).toBeNull();
    expect(packageDir('/app/node_modules/@scope')).toBeNull();
  });
});

describe('collectPackages', () => {
  let root = '';
  afterEach(() => rmSync(root, { recursive: true, force: true }));

  function fakePackage(name: string, version: string) {
    const dir = join(root, 'node_modules', name);
    mkdirSync(join(dir, 'dist'), { recursive: true });
    writeFileSync(join(dir, 'package.json'), JSON.stringify({ name, version }));
    return dir;
  }

  it('names each package once, with its version, from chunks and assets alike', () => {
    root = mkdtempSync(join(tmpdir(), 'bundled-'));
    const svelte = fakePackage('svelte', '5.63.0');
    const font = fakePackage('@fontsource-variable/inter', '5.3.2');
    const bundle = {
      'app.js': {
        type: 'chunk' as const,
        moduleIds: [join(svelte, 'dist/a.js'), join(svelte, 'dist/b.js'), join(root, 'src/x.ts')],
      },
      'inter.woff2': { type: 'asset' as const, originalFileNames: [join(font, 'files/inter.woff2')] },
    };
    expect(collectPackages(Object.values(bundle))).toEqual([
      '@fontsource-variable/inter@5.3.2',
      'svelte@5.63.0',
    ]);
  });

  it('fails on a package whose manifest cannot be read, so no notice is silently lost', () => {
    root = mkdtempSync(join(tmpdir(), 'bundled-'));
    const chunk = { type: 'chunk' as const, moduleIds: [join(root, 'node_modules/gone/index.js')] };
    expect(() => collectPackages([chunk])).toThrow(/gone/);
  });
});

describe('bundledPackages', () => {
  let root = '';
  afterEach(() => rmSync(root, { recursive: true, force: true }));

  it('writes the client build list only, one package per line', () => {
    root = mkdtempSync(join(tmpdir(), 'bundled-'));
    const dir = join(root, 'node_modules', 'clsx');
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'package.json'), JSON.stringify({ name: 'clsx', version: '2.1.1' }));
    const out = join(root, 'out', 'bundled.txt');
    const plugin = bundledPackages(out);
    const hook = plugin.generateBundle as (this: unknown, options: unknown, bundle: unknown) => void;
    const bundle = { 'a.js': { type: 'chunk', moduleIds: [join(dir, 'index.js')] } };

    hook.call({ environment: { name: 'ssr' } }, {}, bundle);
    expect(() => readFileSync(out, 'utf8')).toThrow();

    hook.call({ environment: { name: 'client' } }, {}, bundle);
    expect(readFileSync(out, 'utf8')).toBe('clsx@2.1.1\n');
  });
});
