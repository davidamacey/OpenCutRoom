import { describe, expect, it } from 'vitest';
import type { Skill } from '@scarlet/shared';
import {
  filterSkills,
  insertCommand,
  skillEntries,
  skillIdsFor,
  skillTokenAt,
} from './skillMenu.js';

function skill(name: string, extra: Partial<Skill> = {}): Skill {
  return {
    id: `skl_${name}`,
    name,
    description: `About ${name}`,
    content: `---\nname: ${name}\ndescription: About ${name}\n---\n`,
    enabled: true,
    ...extra,
  } as Skill;
}

const library = [
  skill('captions'),
  skill('tighten', { description: 'Remove pauses and captions gaps' }),
  skill('broll', { favorite: true }),
  skill('off', { enabled: false }),
  skill('dialogue-guide', {
    content: '---\nname: dialogue-guide\nruns: dialogue-pass\n---\n',
  }),
];

describe('skillEntries', () => {
  it('lists enabled skills and a built-in command through its guide, favourites first', () => {
    expect(skillEntries(library).map((e) => e.name)).toEqual([
      'broll',
      'captions',
      'dialogue-guide',
      'dialogue-pass',
      'tighten',
    ]);
    expect(skillEntries(library).find((e) => e.name === 'dialogue-pass')?.id).toBe(
      'skl_dialogue-guide'
    );
  });
});

describe('skillTokenAt', () => {
  it('finds the command the caret is in', () => {
    expect(skillTokenAt('make /cap now', 9)).toMatchObject({ start: 5, end: 9, name: 'cap' });
    expect(skillTokenAt('/', 1)).toMatchObject({ start: 0, end: 1, name: '' });
  });

  it('ignores paths and a caret outside the command', () => {
    expect(skillTokenAt('see /mnt/clip.mov', 8)).toBeUndefined();
    expect(skillTokenAt('make /cap now', 3)).toBeUndefined();
    expect(skillTokenAt('make /cap now', 12)).toBeUndefined();
  });
});

describe('filterSkills', () => {
  it('matches name and description, names that start with the query first', () => {
    const names = filterSkills(skillEntries(library), 'cap').map((e) => e.name);
    expect(names).toEqual(['captions', 'tighten']);
  });
});

describe('insertCommand', () => {
  it('replaces the token and puts the caret after the space', () => {
    const token = skillTokenAt('use /cap please', 8)!;
    expect(insertCommand('use /cap please', token, 'captions')).toEqual({
      text: 'use /captions please',
      caret: 14,
    });
  });
});

describe('skillIdsFor', () => {
  it('returns the ids the commands name, once each', () => {
    expect(skillIdsFor('/captions then /dialogue-pass and /captions', library)).toEqual([
      'skl_captions',
      'skl_dialogue-guide',
    ]);
    expect(skillIdsFor('no commands here', library)).toEqual([]);
  });

  it('lets a built-in command with no guide through', () => {
    expect(skillIdsFor('/tighten-pauses-here', library)).toEqual([]);
  });

  it('refuses a command no enabled skill has', () => {
    expect(() => skillIdsFor('/off', library)).toThrow('No enabled skill named /off.');
  });
});
