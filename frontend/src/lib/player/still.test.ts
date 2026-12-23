import { describe, expect, it } from 'vitest';
import type { Project, Timeline } from '@scarlet/timeline';
import { cutStillUrl } from './still.js';

const project = { id: 'p 1', settings: { fps: 25, width: 1920, height: 1080 } } as Project;
const fileUrl = (path: string) => `/engine/api${path}`;
/** A saved version whose cut runs `seconds` long. */
const version = (id: string, seconds: number) =>
  ({
    version: id,
    tracks: seconds ? [{ clips: [{ kind: 'text', timelineIn: 0, timelineOut: seconds }] }] : [],
  }) as unknown as Timeline;

describe('cutStillUrl', () => {
  it('asks the engine for the monitor-sized frame under the playhead', () => {
    expect(cutStillUrl(fileUrl, project, version('v1', 10), 2.5)).toBe(
      '/engine/api/projects/p%201/versions/v1/frame?view=monitor&frame=62&format=1920x1080%4025'
    );
  });

  it('keeps to the frames the cut has, so the end of the cut still shows a picture', () => {
    expect(cutStillUrl(fileUrl, project, version('v1', 10), 10)).toContain('frame=249&');
    expect(cutStillUrl(fileUrl, project, version('v1', 10), -1)).toContain('frame=0&');
  });

  it("keeps to the asked version's own length, so an undo that shortens the cut never asks past its end", () => {
    // The playhead sat at 12 s on the longer cut; the version after the undo is 8 s long.
    const url = cutStillUrl(fileUrl, project, version('after-undo', 8), 12);
    expect(url).toContain('/versions/after-undo/frame?');
    expect(url).toContain('frame=199&');
  });

  it('has nothing to show for an empty cut', () => {
    expect(cutStillUrl(fileUrl, project, version('v1', 0), 0)).toBeNull();
  });
});
