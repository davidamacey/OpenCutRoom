/** The one shape of a tool that starts a job on the project, or waits for one an earlier call started. */
import { z } from 'zod/v3';
import { ApiError, jobDone, jobErrorText, jobFailed, jobWait, readJob } from './api.js';
import { failure, text } from './results.js';
import type { ToolDeps } from './tools.js';

export const id = (what: string) =>
  z
    .string()
    .regex(/^[A-Za-z0-9_-]{1,128}$/, `That is not a ${what} id.`)
    .optional();

export const jobId = id('job').describe(
  'A jobId an earlier call returned as still running: waits for that job instead of starting a new one.'
);

/** `project_id`, only for a run without a project; typed as present so the SDK can infer the arguments. */
export function projectParam(deps: ToolDeps) {
  return (
    deps.projectId
      ? {}
      : { project_id: id('project').describe('The project to change (see project_list).') }
  ) as { project_id: z.ZodOptional<z.ZodString> };
}

/** What a job that proposed a change tells the model. */
export const PROPOSED =
  "The change is proposed and waits for the editor's review. It is not on the timeline until they keep it, so do not plan other edits around it. Do not place the file yourself and do not start this again.";

interface Start<Tool extends string> {
  tool: Tool;
  /** The route under the project. */
  path: string;
  /** Arguments a new job needs. */
  required: string[];
}

interface JobArgs {
  job_id?: string;
  project_id?: string;
}

/** Starts the job in the project and its mix, or picks up `job_id`, waits, and answers with what `done` makes of it. */
export async function projectJob<Tool extends string>(
  deps: ToolDeps,
  { tool, path, required }: Start<Tool>,
  { job_id, project_id, ...body }: JobArgs & Record<string, unknown>,
  done: (result: unknown) => ReturnType<typeof text>,
  signal?: AbortSignal
) {
  const { api } = deps;
  const wait = jobWait(api, deps.waiting);
  try {
    let started;
    if (job_id) {
      started = readJob(await api.get(`/api/jobs/${encodeURIComponent(job_id)}`, signal));
    } else {
      const project = deps.projectId ?? project_id;
      if (!project) throw new ApiError('Give project_id: no project is selected.');
      const missing = required.filter((key) => body[key] === undefined);
      if (missing.length)
        throw new ApiError(`Give ${missing.join(', ')}, or a job_id to wait for.`);
      started = readJob(
        await api.post(
          `/api/projects/${encodeURIComponent(project)}/${path}`,
          { ...body, branch: deps.branch },
          signal
        )
      );
    }
    const job = await wait(started, signal);
    if (jobFailed(job)) throw new ApiError(jobErrorText(job));
    if (!jobDone(job)) {
      return text(
        JSON.stringify({
          status: 'running',
          jobId: job.id,
          next: `Not ready yet. Call ${tool} again with only job_id to keep waiting. Do not start it again.`,
        })
      );
    }
    return done(job.result);
  } catch (err) {
    return failure(err);
  }
}
