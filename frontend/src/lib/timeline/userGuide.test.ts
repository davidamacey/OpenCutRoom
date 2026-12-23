import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { formatKey } from '#lib/keys.js';
import { SHORTCUT_GROUPS } from './shortcutGroups';

const GUIDE = fileURLToPath(
  new URL('../../../../docs-site/docs/user-guide/timeline-and-transcript.md', import.meta.url)
);

/** The cells of the guide's key table, without its header. */
function guideRows(): string[][] {
  const lines = readFileSync(GUIDE, 'utf-8').split('\n');
  const from = lines.findIndex((l) => /^\|\s*Keys?\s*\|\s*Action\s*\|/.test(l));
  expect(from, 'the key table').toBeGreaterThanOrEqual(0);
  const rows: string[][] = [];
  for (const line of lines.slice(from + 2)) {
    if (!line.startsWith('|')) break;
    rows.push(
      line
        .slice(1, -1)
        .split('|')
        .map((cell) => cell.trim())
    );
  }
  return rows;
}

describe('the user guide’s key table', () => {
  it('lists what the shortcuts sheet lists, from the same tables', () => {
    const sheet = SHORTCUT_GROUPS.flatMap((g) => g.items).map((item) => [
      item.keys.map(formatKey).join(', '),
      item.label,
    ]);
    expect(guideRows()).toEqual(sheet);
  });
});
