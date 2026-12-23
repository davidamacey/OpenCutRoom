import { describe, expect, it, vi } from 'vitest';
import { askColorMatch } from './colorMatch';

const host = {
  online: true,
  agents: [{ id: 'claude-code', installed: true, loggedIn: true, models: ['m'], model: 'm' }],
};
const place = { version: 'v1', playhead: 2, range: null, clipIds: [] };
const clips = { target: 'a', reference: 'b' };

describe('colour match request', () => {
  it('asks the chosen assistant about exactly the two clips', async () => {
    const engine = { hosts: vi.fn(async () => ({ hosts: [host] })), createTask: vi.fn() };
    await askColorMatch(engine as never, 'p1', undefined, clips, place);
    const [projectId, request] = engine.createTask.mock.calls[0]!;
    expect(projectId).toBe('p1');
    expect(request).toMatchObject({
      kind: 'edit',
      agent: 'claude-code',
      context: { clipIds: ['a', 'b'], version: 'v1' },
    });
    expect(request.instruction).toContain('clip a to clip b');
  });

  it('refuses when no assistant is online', async () => {
    const engine = { hosts: vi.fn(async () => ({ hosts: [] })), createTask: vi.fn() };
    await expect(askColorMatch(engine as never, 'p1', undefined, clips, place)).rejects.toThrow(
      /Settings/
    );
    expect(engine.createTask).not.toHaveBeenCalled();
  });
});
