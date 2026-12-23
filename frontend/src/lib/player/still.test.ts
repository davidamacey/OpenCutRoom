import { describe, expect, it } from 'vitest';
import type { Project } from '@scarlet/timeline';
import { cutStillUrl } from './still.js';

const project = { id: 'p 1', settings: { fps: 25, width: 1920, height: 1080 } } as Project;
const fileUrl = (path: string) => `/engine/api${path}`;

describe('cutStillUrl', () => {
  it('asks the engine for the monitor-sized frame under the playhead', () => {
    expect(cutStillUrl(fileUrl, project, 'v1', 2.5, 10)).toBe(
      '/engine/api/projects/p%201/versions/v1/frame?view=monitor&frame=62&format=1920x1080%4025'
    );
  });

  it('keeps to the frames the cut has, so the end of the cut still shows a picture', () => {
    expect(cutStillUrl(fileUrl, project, 'v1', 10, 10)).toContain('frame=249&');
    expect(cutStillUrl(fileUrl, project, 'v1', -1, 10)).toContain('frame=0&');
  });

  it('has nothing to show for an empty cut', () => {
    expect(cutStillUrl(fileUrl, project, 'v1', 0, 0)).toBeNull();
  });
});
