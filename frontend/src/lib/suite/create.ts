// A new engine project filled by a pull.
import { engine } from '#lib/engine/client.js';
import { suite } from './api.js';
import type { PullRequest } from './types.js';

/** Create the project and queue the pull; a project whose pull could not be queued is removed again. */
export async function createFromLibrary(name: string, request: PullRequest): Promise<string> {
  const { project } = await engine.createProject({ name });
  try {
    await suite.pull(project.id, request);
  } catch (error) {
    // The pull's error is the one to show; a failed clean-up leaves only an empty project.
    await engine.deleteProject(project.id).catch(() => undefined);
    throw error;
  }
  return project.id;
}
