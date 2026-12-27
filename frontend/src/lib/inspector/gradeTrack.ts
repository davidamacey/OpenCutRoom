// Following a window through a shot reads frames on the engine's side (the MCP `color_track` tool), so it is a request
// to the assistant, whose change waits for review.
import type { ScarletClient } from '@scarlet/shared';
import {
  gradeMaskBox,
  mediaSourceAt,
  type ChatModel,
  type GradeMask,
  type MediaClip,
} from '@scarlet/timeline';
import { requestRun } from '#lib/chat/agentChoices.js';
import { taskRequest, type RequestPlace } from '#lib/chat/request.js';

const seconds = (value: number) => Math.round(value * 1000) / 1000;

/**
 * What to ask for the grade at effects index `at` of `clip`, whose window was placed with the playhead at `time`
 * (timeline seconds). The grade must have a window.
 */
export function trackInstruction(clip: MediaClip, at: number, time: number): string {
  const source = mediaSourceAt(clip, time);
  const area = gradeMaskBox(clip.effects[at]!.params.mask as GradeMask, source)
    .map((v) => Math.round(v * 1000) / 10)
    .join(', ');
  return (
    `Track the window of the grade at effects index ${at} of clip ${clip.id}. At source second ` +
    `${seconds(source)} of media ${clip.mediaId} the window is at [${area}] ` +
    `(left, top, right, bottom in percent). Follow what is inside it with color_track from ${seconds(clip.sourceIn)} ` +
    `to ${seconds(clip.sourceOut)} source seconds, as far as it stays in one shot. Put the keyframes into that ` +
    "grade's mask only, keeping its other settings and the clip's other effects."
  );
}

export async function askTrackWindow(
  engine: Pick<ScarletClient, 'hosts' | 'createTask'>,
  projectId: string,
  pinned: ChatModel | undefined,
  instruction: string,
  clipId: string,
  place: RequestPlace
): Promise<void> {
  const { hosts } = await engine.hosts();
  await engine.createTask(
    projectId,
    // The marked range is about the cut, not about this window.
    taskRequest(instruction, requestRun(hosts, pinned), [], {
      ...place,
      range: null,
      clipIds: [clipId],
    })
  );
}
