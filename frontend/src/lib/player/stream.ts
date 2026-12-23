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

export type CutStreamLoader = ReturnType<typeof playbackLoader>;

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

/** The engine reads for one version: whole sections, or frame-aligned windows where the engine has them. */
export function versionLoader(
  project: Project,
  version: string,
  windows: boolean | undefined,
  range?: TimeRange
): CutStreamLoader {
  const fps = project.settings.fps;
  const load = playbackLoader(project.id, version, range ? undefined : fps);
  if (windows && !range) load.windowFps = fps;
  return load;
}

export function openVersionStream(
  video: HTMLVideoElement,
  { project, timeline, start, range, windows, fail }: StreamOptions
): CutStreamSession {
  const load = versionLoader(project, timeline.version, windows, range);
  const segments = planPlaybackSegments(project, timeline);
  return openCutStream(video, segments, start, load, fail, range);
}
