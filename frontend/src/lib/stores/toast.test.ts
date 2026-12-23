import { describe, expect, it } from 'vitest';
import { toast } from './toast.svelte.js';

describe('toast', () => {
  it('shows a message once, however many parts of the page say it', () => {
    toast.items = [];
    toast.info('V1 is locked: unlock it to edit its clips.');
    toast.error('V1 is locked: unlock it to edit its clips.');
    toast.error('Nothing to undo.');
    expect(toast.items.map((t) => [t.kind, t.text])).toEqual([
      ['error', 'V1 is locked: unlock it to edit its clips.'],
      ['error', 'Nothing to undo.'],
    ]);
  });
});
