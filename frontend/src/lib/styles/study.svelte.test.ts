import { describe, expect, it, vi } from 'vitest';
import { Study } from './study.svelte.js';

const engine = vi.hoisted(() => ({ learnSession: vi.fn(), uploadLearnVideo: vi.fn() }));
vi.mock('#lib/engine/client.js', () => ({ engine, engineError: (e: Error) => e.message }));

describe('Study', () => {
  it('keeps why an upload was refused when the study is read again', async () => {
    engine.uploadLearnVideo.mockRejectedValue(new Error('Too large.'));
    engine.learnSession.mockResolvedValue({ learnSession: { videos: [] }, edits: [] });
    const study = new Study('ln_1');
    await study.upload([new File(['x'], 'big.mp4')]);
    await study.load();
    expect(study.error).toBe('big.mp4: Too large.');
  });
});
