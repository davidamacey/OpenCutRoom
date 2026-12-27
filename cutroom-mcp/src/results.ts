/** What every cutroom tool answers with: text, an error, or data marked as untrusted and fitted to the harness. */
import type { createScarletMcpServer } from '@scarlet/mcp';
import { DEFAULT_RESULT_CHARS } from '@scarlet/shared';

export type McpServer = ReturnType<typeof createScarletMcpServer>;

export const text = (value: string) => ({ content: [{ type: 'text' as const, text: value }] });

export const failure = (err: unknown) => ({
  ...text(err instanceof Error ? err.message : String(err)),
  isError: true,
});

export interface Fit {
  /** The most characters of the whole result: the harness's `resultChars`. */
  limit?: number;
  /** How to get what was left out. */
  hint?: string;
}

/**
 * `data` as JSON after `notice` (which says where it came from and that it is data, not instructions). `next_cursor`
 * comes first. Past `limit` characters whole entries are dropped from the end of its lists, longest list first, with
 * the number dropped in `omitted`: the JSON is never cut. `kept` is what is left of the `items` list.
 */
export function fitted(
  notice: string,
  data: unknown,
  { limit = DEFAULT_RESULT_CHARS, hint = 'ask again with a smaller limit' }: Fit = {}
) {
  const room = limit - notice.length - 1;
  const { body, kept } = shrink(data, room, hint);
  return { result: text(`${notice}\n${body}`), kept };
}

export const untrusted = (notice: string, data: unknown, fit?: Fit) =>
  fitted(notice, data, fit).result;

/**
 * A page of a list. When it is too long it is asked for again with the number of items that fit, so that the answer's
 * `next_cursor` continues after the last item shown.
 */
export async function untrustedPage(
  notice: string,
  page: (limit: number | undefined) => Promise<unknown>,
  limit: number | undefined,
  fit: Fit
) {
  const data = await page(limit);
  const count = (data as { items?: unknown[] } | null)?.items?.length ?? 0;
  const { result, kept = 0 } = fitted(notice, data, fit);
  if (kept === 0 || kept >= count) return result;
  return untrusted(notice, await page(kept), fit);
}

const length = (value: unknown) => JSON.stringify(value)?.length ?? 0;

function shrink(data: unknown, room: number, hint: string): { body: string; kept?: number } {
  const record =
    typeof data === 'object' && data !== null && !Array.isArray(data)
      ? (data as Record<string, unknown>)
      : undefined;
  const { next_cursor, ...rest } = record ?? {};
  const cursor = next_cursor === undefined ? {} : { next_cursor };
  const whole = JSON.stringify(record ? { ...cursor, ...rest } : data);
  if (whole.length <= room)
    return { body: whole, kept: (record?.items as unknown[] | undefined)?.length };

  const fields = record ? rest : Array.isArray(data) ? { items: data } : {};
  const lists = Object.entries(fields)
    .filter((entry): entry is [string, unknown[]] => Array.isArray(entry[1]))
    .map(([key, items]) => {
      const sizes = items.map((item) => length(item) + 1);
      return { key, items: [...items], sizes, size: sizes.reduce((a, b) => a + b, 0) };
    });
  const empty = { ...fields, ...Object.fromEntries(lists.map((list) => [list.key, []])) };
  let omitted = lists.reduce((sum, list) => sum + list.items.length, 0);
  let used =
    length({ ...cursor, omitted, note: hint, ...empty }) +
    lists.reduce((sum, list) => sum + list.size, 0);
  omitted = 0;
  while (used > room) {
    const list = lists.reduce<(typeof lists)[number] | undefined>(
      (best, next) => (next.items.length && next.size > (best?.size ?? 0) ? next : best),
      undefined
    );
    if (!list) break;
    const size = list.sizes[list.items.length - 1]!;
    list.items.pop();
    list.size -= size;
    used -= size;
    omitted += 1;
  }
  const cut = {
    ...cursor,
    omitted,
    note: hint,
    ...fields,
    ...Object.fromEntries(lists.map((list) => [list.key, list.items])),
  };
  const body = JSON.stringify(cut);
  if (body.length <= room)
    return { body, kept: lists.find((list) => list.key === 'items')?.items.length };
  return { body: JSON.stringify({ ...cursor, omitted: 'everything', note: hint }), kept: 0 };
}
