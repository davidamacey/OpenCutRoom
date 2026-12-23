// The picture of the cut at one frame, drawn by the engine with every layer, effect and caption: what the monitor
// shows while the stream has no decoded frame there yet (Scarlet's own player does the same, `versionFrameUrl`).
import type { Project } from '@scarlet/timeline';

export function cutStillUrl(
  fileUrl: (path: string) => string,
  project: Pick<Project, 'id' | 'settings'>,
  version: string,
  time: number,
  duration: number
): string | null {
  const { fps, width, height } = project.settings;
  const last = Math.ceil(duration * fps - 1e-6) - 1;
  if (last < 0) return null;
  const frame = Math.max(0, Math.min(last, Math.floor(time * fps + 1e-7)));
  const url = new URL(
    fileUrl(
      `/projects/${encodeURIComponent(project.id)}/versions/${encodeURIComponent(version)}/frame`
    ),
    'http://origin.invalid'
  );
  url.searchParams.set('view', 'monitor');
  url.searchParams.set('frame', String(frame));
  url.searchParams.set('format', `${width}x${height}@${fps}`);
  return url.origin === 'http://origin.invalid' ? url.pathname + url.search : url.toString();
}
