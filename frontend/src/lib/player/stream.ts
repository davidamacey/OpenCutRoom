// Opens Scarlet's cut stream on one version of a project: the whole cut, or one stretch of it for a comparison.
// First: the copied stream player needs crypto.randomUUID, which plain HTTP hides.
import './secureContext.js';
import {
  planPlaybackSegments,
  type Project,
  type TimeRange,
  type Timeline,
} from '@scarlet/timeline';
import { openCutStream, playbackLoader, type CutStreamSession } from '#lib/scarlet/cutStream.js';

export interface StreamOptions {
  project: Project;
  timeline: Timeline;
  start: number;
  /** Play only this stretch. */
  range?: TimeRange;
  /** The engine confirmed frame-aligned playback windows. */
  windows?: boolean;
  fail: (error: unknown) => void;
}

export function openVersionStream(
  video: HTMLVideoElement,
  { project, timeline, start, range, windows, fail }: StreamOptions
): CutStreamSession {
  const fps = project.settings.fps;
  const load = playbackLoader(project.id, timeline.version, range ? undefined : fps);
  if (windows && !range) load.windowFps = fps;
  const segments = planPlaybackSegments(project, timeline);
  return openCutStream(video, segments, start, load, fail, range);
}
