import { describe, expect, it, vi } from 'vitest';
import { media } from '#lib/timeline/testFixtures.js';
import { askTrackWindow, trackInstruction } from './gradeTrack';

const clip = media('b', 4, 10, 14, {
  speed: 2,
  effects: [
    { type: 'lut', params: {}, enabled: true },
    {
      type: 'grade',
      enabled: true,
      params: { exposure: 1, mask: { box: [0.1, 0.2, 0.5, 0.75] } },
    },
  ],
});

describe('tracking the window', () => {
  it('names the clip, the grade, where the box sits and over what to follow it', () => {
    const words = trackInstruction(clip, 1, 5);
    expect(words).toContain('clip b');
    expect(words).toContain('effects index 1');
    expect(words).toContain('media m1');
    expect(words).toContain('[10, 20, 50, 75]');
    // One second into a clip at double speed is two seconds into its source.
    expect(words).toContain('source second 12');
    expect(words).toContain('from 10 to 14');
    expect(words).toContain('color_track');
  });

  it('asks as an ordinary request, so the change waits for review', async () => {
    const engine = {
      hosts: vi.fn().mockResolvedValue({
        hosts: [
          {
            online: true,
            agents: [{ id: 'claude', installed: true, loggedIn: true, models: ['m'], model: 'm' }],
          },
        ],
      }),
      createTask: vi.fn().mockResolvedValue({}),
    };
    await askTrackWindow(engine as never, 'p1', undefined, 'Track it.', 'b', {
      version: 'v1',
      playhead: 5,
      range: { start: 0, end: 1 },
      clipIds: ['x'],
    });
    const [projectId, body] = engine.createTask.mock.calls[0]!;
    expect(projectId).toBe('p1');
    expect(body.instruction).toBe('Track it.');
    expect(body.context).toMatchObject({ version: 'v1', time: 5, clipIds: ['b'] });
    expect(body.context).not.toHaveProperty('markedRange');
    expect(JSON.stringify(body)).not.toContain('autoApprove');
  });
});
