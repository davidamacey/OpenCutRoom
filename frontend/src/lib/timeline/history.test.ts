import { describe, expect, it } from 'vitest';
import { redoTarget, undoTarget, type VersionNode } from './history';

const v = (version: string, parent: string | null, revertsVersion?: string): VersionNode => ({
  version,
  parent,
  revertsVersion,
});

/** root, two edits, then undo of the second and of the first. */
const chain = [
  v('root', null),
  v('e1', 'root'),
  v('e2', 'e1'),
  v('r2', 'e2', 'e2'),
  v('r1', 'r2', 'e1'),
];

describe('undoTarget', () => {
  it('is the newest edit still standing', () => {
    expect(undoTarget(chain.slice(0, 3), 'e2')).toBe('e2');
    expect(undoTarget(chain.slice(0, 4), 'r2')).toBe('e1');
  });

  it('is nothing once only the first version is left', () => {
    expect(undoTarget(chain, 'r1')).toBeNull();
    expect(undoTarget(chain.slice(0, 1), 'root')).toBeNull();
  });
});

describe('redoTarget', () => {
  it('is the newest undo not yet redone', () => {
    expect(redoTarget(chain, 'r1')).toBe('r1');
    const redone = [...chain, v('x1', 'r1', 'r1')];
    expect(redoTarget(redone, 'x1')).toBe('r2');
    expect(redoTarget([...redone, v('x2', 'x1', 'r2')], 'x2')).toBeNull();
  });

  it('is nothing after a new edit', () => {
    expect(redoTarget([...chain, v('e3', 'r1')], 'e3')).toBeNull();
  });

  it('undoes a redone edit again', () => {
    const redone = [...chain, v('x1', 'r1', 'r1')];
    expect(undoTarget(redone, 'x1')).toBe('e1');
  });
});
