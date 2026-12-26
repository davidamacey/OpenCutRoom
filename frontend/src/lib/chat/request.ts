// The body of a new request (contracts/scarlet.md §3.7): the words, the skills they name, and where the editor was.
import type { CreateTaskRequest } from '@scarlet/shared';
import type { ChatModel } from '@scarlet/timeline';

/** Where the editor is when they press Send, from the editor session. */
export interface RequestPlace {
  version: string | undefined;
  playhead: number;
  range: { start: number; end: number } | null;
  clipIds: readonly string[];
}

/** What else a chat message says about its request. */
export interface RequestOptions {
  /** The conversation it follows on in. */
  threadId?: string;
  /** Have the engine queue a second pass that checks the edit, once it is saved. */
  doubleCheck?: boolean;
}

export function taskRequest(
  instruction: string,
  run: ChatModel,
  skillIds: readonly string[],
  place: RequestPlace,
  { threadId, doubleCheck }: RequestOptions = {}
): CreateTaskRequest {
  const { version, playhead, range, clipIds } = place;
  return {
    kind: 'edit',
    ...run,
    instruction,
    context: {
      ...(skillIds.length > 0 && { skillIds: [...skillIds] }),
      ...(version && { version }),
      time: range ? range.start : playhead,
      ...(range && {
        end: range.end,
        markedRange: { ...(version && { version }), start: range.start, end: range.end },
      }),
      ...(clipIds.length > 0 && { clipIds: [...clipIds] }),
      ...(threadId && { threadId }),
      ...(doubleCheck && { doubleCheck }),
    },
  };
}
