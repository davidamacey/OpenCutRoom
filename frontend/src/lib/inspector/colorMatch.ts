// Matching one clip's colour to another reads frames on the engine's side (the MCP `color_match` tool), so it is a
// request to the assistant.
import type { ScarletClient } from '@scarlet/shared';
import type { ChatModel } from '@scarlet/timeline';
import { agentChoices, runChoiceOf, selectChoice } from '#lib/chat/agentChoices.js';
import { taskRequest, type RequestPlace } from '#lib/chat/request.js';

export async function askColorMatch(
  engine: Pick<ScarletClient, 'hosts' | 'createTask'>,
  projectId: string,
  pinned: ChatModel | undefined,
  clips: { target: string; reference: string },
  place: RequestPlace
): Promise<void> {
  const { hosts } = await engine.hosts();
  const { choice } = selectChoice(agentChoices(hosts), pinned);
  if (!choice) throw new Error('No assistant is available. Set one up in Settings.');
  const instruction =
    `Match the colour of clip ${clips.target} to clip ${clips.reference}. Use color_match and put the fitted ` +
    'grade on the first clip only, keeping its other effects.';
  await engine.createTask(
    projectId,
    taskRequest(instruction, runChoiceOf(choice, pinned?.effort), [], {
      ...place,
      clipIds: [clips.target, clips.reference],
    })
  );
}
