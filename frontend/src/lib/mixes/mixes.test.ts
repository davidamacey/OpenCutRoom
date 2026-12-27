import { describe, expect, it, vi } from 'vitest';
import { createMix, mixName, openMix, SHAPES, type Branch } from './mixes';

const engine = () => ({ switchBranch: vi.fn(async () => ({ project: {} })) }) as never;
const calls = (e: unknown) => (e as { switchBranch: ReturnType<typeof vi.fn> }).switchBranch.mock;
const branch = (name: string, head: string | null) => ({ name, head }) as Branch;

describe('mixes', () => {
  it('offers the fixed shapes', () => {
    expect(SHAPES).toEqual(['16:9', '9:16', '1:1', '4:5']);
  });

  it('names a mix after its shape, numbering a repeat', () => {
    expect(mixName('9:16', [branch('main', null)])).toBe('9:16');
    expect(mixName('9:16', [branch('9:16', null), branch('9:16 2', null)])).toBe('9:16 3');
  });

  it('makes a mix from the main cut even while another mix is open', async () => {
    const e = engine();
    await createMix(
      e,
      { id: 'p', head: 'v9', branch: '1:1' },
      [branch('main', 'v5'), branch('1:1', 'v9')],
      '9:16'
    );
    expect(calls(e).calls[0]).toEqual(['p', '9:16', 'v9', '1:1', 'v5', { aspect: '9:16' }]);
  });

  it('makes it from the main cut as open, not as last listed', async () => {
    const e = engine();
    await createMix(e, { id: 'p', head: 'v6', branch: 'main' }, [branch('main', 'v5')], '9:16');
    expect(calls(e).calls[0]).toEqual(['p', '9:16', 'v6', 'main', 'v6', { aspect: '9:16' }]);
  });

  it('starts from the footage before the first saved edit', async () => {
    const e = engine();
    await createMix(e, { id: 'p', head: null, branch: undefined }, [], '1:1');
    expect(calls(e).calls[0]).toEqual(['p', '1:1', null, 'main', null, { aspect: '1:1' }]);
  });

  it('switches without making a version', async () => {
    const e = engine();
    await openMix(e, { id: 'p', head: 'v1', branch: 'main' }, '9:16');
    expect(calls(e).calls[0]).toEqual(['p', '9:16', 'v1', 'main']);
  });
});
