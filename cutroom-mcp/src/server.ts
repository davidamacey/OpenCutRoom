import type { CliOptions } from '@scarlet/mcp/cli';
import { createScarletMcpServer } from '@scarlet/mcp';
import { agentCapabilities, ScarletClient, taskCapabilities } from '@scarlet/shared';
import { createApi } from './api.js';
import { registerCueTools } from './cueTools.js';
import { loadConfig } from './config.js';
import { registerMusicFitTools } from './musicFitTools.js';
import { registerMusicTools } from './musicTools.js';
import { registerReelTools } from './reelTools.js';
import { registerSoundGenTools } from './soundGenTools.js';
import { registerSoundLibraryTools } from './soundLibraryTools.js';
import { registerSoundTools } from './soundTools.js';
import { registerCutroomTools } from './tools.js';
import { registerVoiceTools } from './voiceTools.js';

/**
 * Scarlet's server for this run with our tools added, not yet connected. The client and context follow `main` in
 * Scarlet's packages/mcp/src/cli.ts (v0.1.1666), which connects internally and gives no server to add tools to.
 */
export async function createCutroomServer(opts: CliOptions, env: NodeJS.ProcessEnv = process.env) {
  if (!opts.server) throw new Error('missing --server (or SCARLET_SERVER)');
  const author = {
    type: 'agent' as const,
    id: opts.agent ?? 'agent',
    name: opts.agent ?? 'agent',
    model: opts.model,
  };
  const client = new ScarletClient({ baseUrl: opts.server, token: opts.token });
  const api = createApi(() => loadConfig(env));

  if (!opts.task) {
    await client.settings();
    const followLatest = !opts.project || opts.project.toLowerCase() === 'latest';
    const projectId = followLatest ? undefined : opts.project;
    const server = createScarletMcpServer(client, {
      projectId,
      allowProjectSwitch: true,
      followLatest,
      agent: opts.agent,
      capabilities: agentCapabilities(opts.agent, env.SCARLET_AGENT_CAPS, opts.model),
      workDir: opts.workDir,
      author,
    });
    const { resultChars, images } = agentCapabilities(
      opts.agent,
      env.SCARLET_AGENT_CAPS,
      opts.model
    );
    registerCutroomTools(server, { api, projectId, resultChars, images });
    registerVoiceTools(server, { api, projectId, resultChars });
    registerSoundGenTools(server, { api, projectId, resultChars });
    registerSoundLibraryTools(server, { api, projectId, resultChars });
    registerCueTools(server, { api, projectId, resultChars });
    registerMusicTools(server, { api, projectId, resultChars });
    registerMusicFitTools(server, { api, projectId, resultChars });
    registerSoundTools(server, { api, projectId, resultChars });
    registerReelTools(server, { api, projectId, resultChars });
    return server;
  }

  const [, assignment] = await Promise.all([
    client.settings(),
    client.forProject(opts.project!).task(opts.task, 'none'),
  ]);
  const task = assignment?.task;
  if (assignment?.checksTaskAttempts !== true)
    throw new Error('Update the Scarlet engine to use task-scoped editing tools.');
  const taskStartedAt = env.SCARLET_TASK_STARTED_AT ?? task?.startedAt;
  if (
    !task ||
    task.id !== opts.task ||
    task.projectId !== opts.project ||
    !taskStartedAt ||
    task.startedAt !== taskStartedAt ||
    !['claimed', 'running'].includes(task.state)
  ) {
    throw new Error('This task attempt is no longer active.');
  }
  const server = createScarletMcpServer(client, {
    projectId: opts.project!,
    taskId: opts.task,
    taskStartedAt,
    task,
    agent: opts.agent,
    capabilities: taskCapabilities(task, env.SCARLET_AGENT_CAPS),
    ...(assignment.listener && { listener: assignment.listener }),
    ...(assignment.watcher && { watcher: assignment.watcher }),
    ...(assignment.imageGenerator && { imageGenerator: assignment.imageGenerator }),
    ...(env.SCARLET_GEMINI_DIR && { geminiDir: env.SCARLET_GEMINI_DIR }),
    ...(assignment.taskModels?.length && { taskModels: assignment.taskModels }),
    workDir: opts.workDir,
    author,
  });
  const { resultChars, images } = taskCapabilities(task, env.SCARLET_AGENT_CAPS);
  // A check that may only read evidence gets nothing of ours: generation spends GPU time.
  if (!task.context.evidenceOnly) {
    registerCutroomTools(server, { api, projectId: opts.project, resultChars, images });
    registerVoiceTools(server, {
      api,
      projectId: opts.project,
      branch: task.context.branch,
      resultChars,
    });
    registerSoundGenTools(server, {
      api,
      projectId: opts.project,
      branch: task.context.branch,
      resultChars,
    });
    registerSoundLibraryTools(server, {
      api,
      projectId: opts.project,
      branch: task.context.branch,
      resultChars,
    });
    registerMusicTools(server, { api, projectId: opts.project, resultChars });
    registerMusicFitTools(server, {
      api,
      projectId: opts.project,
      branch: task.context.branch,
      resultChars,
    });
    // Listening spends GPU time, so it is not for a check that may only read evidence.
    registerSoundTools(server, { api, projectId: opts.project, resultChars });
  }
  // Cues and the reel check only read: a check that may only read evidence gets them too.
  registerCueTools(server, { api, projectId: opts.project, resultChars });
  registerReelTools(server, {
    api,
    projectId: opts.project,
    branch: task.context.branch,
    resultChars,
  });
  return server;
}
