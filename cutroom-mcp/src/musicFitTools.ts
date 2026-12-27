/**
 * `fit_music`: a song cut on its bars to a length, through cutroom. It proposes the change; the editor reviews it.
 */
import { z } from 'zod/v3';
import type { McpServer } from './results.js';
import type { ToolDeps } from './tools.js';
import { id, jobId } from './jobTool.js';
import { voiceJob } from './voiceTools.js';

export const MUSIC_FIT_TOOL_NAMES = ['fit_music'] as const;

const DAY_S = 86_400;

export function registerMusicFitTools(
  server: Pick<McpServer, 'registerTool'>,
  deps: ToolDeps
): void {
  // Absent from the schema when the run has a project; typed as present so the SDK can infer the arguments.
  const projectParam = (
    deps.projectId
      ? {}
      : { project_id: id('project').describe('The project to change (see project_list).') }
  ) as { project_id: z.ZodOptional<z.ZodString> };

  server.registerTool(
    'fit_music',
    {
      description:
        'Make a song last as long as the video, or a length you give, by taking whole bars out of its middle: its intro and ending stay, the join falls on a bar with a short crossfade, and nothing is sped up. The result is within half a bar of the length. Give clip_id for a song on a sound track, or media_id for one in the project that is not placed yet: it goes on the Music track, in the same change. It says so when the song is too short or its bars are unclear. It proposes the change for review.',
      inputSchema: {
        clip_id: id('clip').describe("The song's clip on the timeline. Give this or media_id."),
        media_id: id('media').describe('A song in the project that is not on the timeline.'),
        at: z
          .number()
          .min(0)
          .max(DAY_S)
          .optional()
          .describe('With media_id: where it starts, in timeline seconds (default 0).'),
        target_s: z
          .number()
          .positive()
          .max(DAY_S)
          .optional()
          .describe('How long it is to play, in seconds. Leave out to end with the picture.'),
        job_id: jobId,
        ...projectParam,
      },
    },
    async (args, extra) =>
      voiceJob(
        deps,
        'fit_music',
        'fit',
        args,
        [],
        extra.signal,
        ({ length_s, target_s, joins_s }) => ({ length_s, target_s, joins_s })
      )
  );
}
