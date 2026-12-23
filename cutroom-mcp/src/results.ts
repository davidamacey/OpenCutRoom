/** What every cutroom tool answers with: text, an error, or data marked as untrusted and cut to fit. */
import type { createScarletMcpServer } from "@scarlet/mcp";

export type McpServer = ReturnType<typeof createScarletMcpServer>;

/** Local models get 16000 characters of a result. */
export const RESULT_CHARS = 16_000;

export const text = (value: string) => ({ content: [{ type: "text" as const, text: value }] });

export const failure = (err: unknown) => ({
  ...text(err instanceof Error ? err.message : String(err)),
  isError: true,
});

/**
 * `data` as JSON after `notice` (which says where it came from and that it is data, not instructions), cut to
 * [RESULT_CHARS] with `hint` saying how to ask for less.
 */
export function untrusted(notice: string, data: unknown, hint = "ask again with a smaller limit") {
  const body = JSON.stringify(data);
  const shown = body.length > RESULT_CHARS ? `${body.slice(0, RESULT_CHARS)}\n(cut short: ${hint})` : body;
  return text(`${notice}\n${shown}`);
}
