// Draws the diagrams of the site: diagrams/*.json -> static/img/diagrams/*-{light,dark}.svg in the site's own colours.
//
//   ARCHIFY=<archify skill>/bin/archify.mjs node docs-site/diagrams/export.mjs
//
// The JSON files are archify's (https://github.com/tt-a1i/archify, Apache-2.0, whose notice stays inside each SVG).
// The browser is the one Playwright installs for frontend/.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium } from '../../frontend/node_modules/playwright/index.mjs';

const archify = process.env.ARCHIFY;
if (!archify) throw new Error('Set ARCHIFY to the path of archify.mjs');
const here = import.meta.dirname;
const out = join(here, '../static/img/diagrams');

// Green is ours, blue is Scarlet's, sand is yours, grey is optional or stored, red leaves the computer.
const names = ['text', 'muted', 'line', 'page', 'arrow', 'ours', 'oursFill', 'scarlet', 'scarletFill'];
names.push('yours', 'yoursFill', 'other', 'otherFill', 'leaves', 'leavesFill');
const palettes = {
  light:
    '#211d18 #55594f #cdd5cf #ffffff #5f7068 #1b6a50 #d7eae1 #2f6b80 #e0ecf0 #94803f #f3efe0 #87958d #f0f3ee #c2341c #f9e3da',
  dark: '#eef3ef #b3c1b9 #3b4a44 #111816 #8fa39a #82cdae #1d3a30 #7fb4c6 #1b3038 #c9b26a #302b1d #6f8a80 #1f2a26 #ff8a70 #40231a',
};

function css(theme) {
  const c = Object.fromEntries(palettes[theme].split(' ').map((value, i) => [names[i], value]));
  return `
:root, svg {
  --bg: ${c.page}; --mask: ${c.page}; --panel: ${c.page}; --grid: transparent; --canvas-dot: transparent;
  --text: ${c.text}; --text-muted: ${c.muted}; --text-dim: ${c.muted}; --text-faint: ${c.muted};
  --panel-border: ${c.line}; --lane-stroke: ${c.line}; --arrow: ${c.arrow}; --arrow-emphasis: ${c.ours};
  --backend-stroke: ${c.ours}; --backend-fill: ${c.oursFill};
  --frontend-stroke: ${c.scarlet}; --frontend-fill: ${c.scarletFill};
  --database-stroke: ${c.yours}; --database-fill: ${c.yoursFill};
  --external-stroke: ${c.other}; --external-fill: ${c.otherFill};
  --cloud-stroke: ${c.leaves}; --cloud-fill: ${c.leavesFill};
  --security-stroke: ${c.leaves}; --security-fill: ${c.leavesFill};
}
svg, svg text { font-family: system-ui, -apple-system, 'Segoe UI', 'Noto Sans', sans-serif !important; }
.a-dashed { stroke: ${c.arrow} !important; }
.m-dashed { fill: ${c.arrow} !important; }
.t-cloud { fill: ${c.ours} !important; }
.t-edge-dashed { fill: ${c.muted} !important; }
[data-graph-role='structural-frame'] { fill: none !important; stroke: ${c.ours} !important; }
[data-graph-role='structural-frame-label-mask'] { fill: ${c.page} !important; stroke: none !important; }
[data-graph-role='structural-frame-label'] { fill: ${c.ours} !important; }
`;
}

/** Trims the canvas to what is drawn. */
function trim(svg) {
  const box = { left: Infinity, top: Infinity, right: -Infinity, bottom: -Infinity };
  for (const el of svg.querySelectorAll('[data-node-id], [data-edge-from], [data-graph-role="structural-frame"]')) {
    const b = el.getBBox();
    box.left = Math.min(box.left, b.x);
    box.top = Math.min(box.top, b.y);
    box.right = Math.max(box.right, b.x + b.width);
    box.bottom = Math.max(box.bottom, b.y + b.height);
  }
  const [x, y] = [Math.floor(box.left) - 6, Math.floor(box.top) - 6];
  return [x, y, Math.ceil(box.right) + 6 - x, Math.ceil(box.bottom) + 6 - y];
}

const work = mkdtempSync(join(tmpdir(), 'diagrams-'));
mkdirSync(out, { recursive: true });
const browser = await chromium.launch();
try {
  for (const file of readdirSync(here).filter((name) => name.endsWith('.json'))) {
    const name = file.replace('.json', '');
    const html = join(work, `${name}.html`);
    const args = ['deliver', 'architecture', join(here, file), html, '--quality', 'showcase'];
    execFileSync('node', [archify, ...args, '--repo-root', join(here, '../..')], { stdio: ['ignore', 'ignore', 'inherit'] });
    const page = await browser.newPage();
    await page.goto(`file://${html}`);
    for (const theme of Object.keys(palettes)) {
      const button = `button[data-format="svg-${theme}"]`;
      const [download] = await Promise.all([
        page.waitForEvent('download'),
        page.evaluate((selector) => document.querySelector(selector).click(), button),
      ]);
      const raw = readFileSync(await download.path(), 'utf8');
      const styled = raw
        .replace(/@font-face\s*\{[^}]*\}/g, '')
        .replace('</style>', `${css(theme)}</style>`)
        .replace(/(<rect x="[-\d.]+" y="[-\d.]+" width="[\d.]+" height="[\d.]+") fill="#[0-9a-f]{6}"\/>/, '$1 fill="none"/>');
      const drawing = await browser.newPage();
      const path = join(work, `${name}-${theme}.svg`);
      writeFileSync(path, styled);
      await drawing.goto(`file://${path}`);
      const box = await drawing.evaluate(`(${trim})(document.documentElement)`);
      await drawing.close();
      const sized = styled.replace(/<svg[^>]*>/, (tag) =>
        tag
          .replace(/ (style|width|height)="[^"]*"/g, '')
          .replace(/viewBox="[^"]*"/, `viewBox="${box.join(' ')}" width="${box[2]}" height="${box[3]}"`),
      );
      writeFileSync(join(out, `${name}-${theme}.svg`), sized.replace(/[ \t]+$/gm, '').trimEnd() + '\n');
      console.log(`${name}-${theme}.svg ${box[2]}x${box[3]}`);
    }
    await page.close();
  }
} finally {
  await browser.close();
  rmSync(work, { recursive: true });
}
