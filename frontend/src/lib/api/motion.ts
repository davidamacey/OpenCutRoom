// cutroom's smooth slow motion (crates/cutroom-server/src/wire/smooth.rs); it answers with a job.
import { startJob } from '#lib/api/jobs.js';

/** `branch` is the mix on screen: another can be open when the job ends. */
export const startSmooth = (projectId: string, clipId: string, branch?: string) =>
  startJob(`/projects/${encodeURIComponent(projectId)}/smooth-motion`, { clip_id: clipId, branch });
