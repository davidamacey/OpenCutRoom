import { describe, expect, it } from 'vitest';
import { taskRequest } from './request.js';

const run = { agent: 'claude' as const, model: 'opus' };

describe('taskRequest', () => {
  it('sends the playhead, version and skills', () => {
    expect(
      taskRequest('/captions please', run, ['skl_1'], {
        version: 'ver_1',
        playhead: 12.5,
        range: null,
        clipIds: [],
      })
    ).toEqual({
      kind: 'edit',
      agent: 'claude',
      model: 'opus',
      instruction: '/captions please',
      context: { skillIds: ['skl_1'], version: 'ver_1', time: 12.5 },
    });
  });

  it('sends a marked range, the selected clips and the thread it follows', () => {
    const request = taskRequest(
      'shorten this',
      run,
      [],
      { version: 'ver_1', playhead: 1, range: { start: 3, end: 8 }, clipIds: ['clp_1'] },
      'tsk_0'
    );
    expect(request.context).toEqual({
      version: 'ver_1',
      time: 3,
      end: 8,
      markedRange: { version: 'ver_1', start: 3, end: 8 },
      clipIds: ['clp_1'],
      threadId: 'tsk_0',
    });
  });
});
