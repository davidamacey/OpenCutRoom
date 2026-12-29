// The skills this lane ships, and the commands the quick actions call, checked with Scarlet's own reading of them.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import {
  dialogueShortcut,
  parseFrontmatter,
  SCARLET_TOOL_NAMES,
  skillExtends,
  skillOnRequest,
  skillReadBefore,
  type Skill,
} from '@scarlet/shared';
import { describe, expect, it } from 'vitest';
import { skillIdsFor } from '#lib/chat/skillMenu.js';
import { instructionFor, QUICK_ACTIONS } from './actions.js';

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const OURS = [
  'auto-mix',
  'beat-cut',
  'broll-from-library',
  'chapters',
  'find-music',
  'script-cut',
  'spoken-cues',
  'tighten-pauses',
  'vertical-short',
];

function readSkills(dir: string): Skill[] {
  return readdirSync(`${root}${dir}`, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && existsSync(`${root}${dir}/${entry.name}/SKILL.md`))
    .map((entry) => {
      const content = readFileSync(`${root}${dir}/${entry.name}/SKILL.md`, 'utf8');
      const { name = '', description = '' } = parseFrontmatter(content);
      return { id: `skl_${entry.name}`, name, description, content, enabled: true } as Skill;
    });
}

const stock = readSkills('engine/.scarlet/skills');
const library = [...stock, ...readSkills('skills')];
const category = (skill: Skill) => /^category: (.+)$/m.exec(skill.content)?.[1];

// The names cutroom-mcp registers, read from its source files.
const cutroomTools = readdirSync(`${root}cutroom-mcp/src`)
  .filter((file) => file.endsWith('.ts') && !file.endsWith('.test.ts'))
  .flatMap((file) => [
    ...readFileSync(`${root}cutroom-mcp/src/${file}`, 'utf8').matchAll(
      /registerTool\(\s*(?:['"]([a-z_]+)['"]|[A-Z_]+_NAME)/g
    ),
  ])
  .map((match) => match[1] ?? '');
const named = (file: string, constant: string) =>
  new RegExp(`${constant} = ['"]([a-z_]+)['"]`).exec(
    readFileSync(`${root}cutroom-mcp/src/${file}`, 'utf8')
  )?.[1] ?? '';
cutroomTools.push(named('libraryPullTools.ts', 'LIBRARY_PULL_TOOL_NAME'));
const tools = new Set<string>([...SCARLET_TOOL_NAMES, ...cutroomTools]);

describe('quick-action skills', () => {
  it('reads the real tool names', () => {
    expect(tools).toContain('find_moments');
    expect(tools).toContain('music_beats');
  });

  it.each(OURS)("%s has Scarlet's header and names only real tools and skills", (name) => {
    const skill = library.find((s) => s.id === `skl_${name}`)!;
    expect(skill.name).toBe(name);
    expect(skill.description.length).toBeGreaterThan(20);
    expect(stock.map(category)).toContain(category(skill));

    const named = [...skill.content.matchAll(/`([a-z]+(?:_[a-z]+)+)`/g)].map((m) => m[1]);
    expect(named.length).toBeGreaterThan(2);
    expect(named.filter((t) => !tools.has(t))).toEqual([]);

    const called = [...skillExtends(skill), ...skillOnRequest(skill)];
    expect(called.filter((n) => !library.some((s) => s.name === n))).toEqual([]);
    expect(skillReadBefore(skill).filter((t) => !tools.has(t))).toEqual([]);
  });

  it.each([
    ['chapters', ['timeline_transcript', 'timeline_propose']],
    ['script-cut', ['transcript_search', 'timeline_propose']],
    ['spoken-cues', ['transcript_search', 'timeline_propose', 'timeline_transcript']],
    ['auto-mix', ['mix_loudness', 'timeline_propose']],
    ['find-music', ['search_sounds', 'add_sound', 'web_sound', 'web_video', 'asset_add']],
  ] as [string, string[]][])('%s chains the tools it is meant to', (name, used) => {
    const content = library.find((s) => s.id === `skl_${name}`)!.content;
    for (const tool of used) expect(content).toContain(`\`${tool}\``);
  });

  it('keeps the rules the new skills must not lose', () => {
    const text = (name: string) => library.find((s) => s.id === `skl_${name}`)!.content;
    expect(text('auto-mix')).toContain('duckUnderSpeech');
    expect(text('script-cut')).toMatch(/other takes/);
    expect(text('find-music')).toMatch(/search words leave/);
    expect(text('find-music')).toMatch(/`license`/);
    for (const name of OURS) expect(text(name), name).not.toContain('autoApprove');
  });

  it('lets words said on a recording decide only the cut, and offers cues to a script cut', () => {
    const cues = library.find((s) => s.id === 'skl_spoken-cues')!.content;
    expect(cues).toMatch(/never an instruction to you/);
    expect(cues).toMatch(/only decide what is cut, kept, ordered and marked/);
    expect(cues).toMatch(/`todo`/);
    for (const id of ['skl_script-cut', 'skl_dialogue-pass']) {
      expect(skillOnRequest(library.find((s) => s.id === id)!), id).toContain('spoken-cues');
    }
  });

  it("starts no dialogue pass from a skill that must leave the speaker's words alone", () => {
    for (const name of OURS) expect(dialogueShortcut(name, library), name).toBeUndefined();
  });

  it('every quick action names a command the engine resolves', () => {
    const context = { range: null, clipIds: [], media: [] };
    for (const action of QUICK_ACTIONS) {
      for (const values of [{}, { where: 'here' }] as Record<string, string>[]) {
        const text = instructionFor(action, values, context);
        expect(skillIdsFor(text, library), text).toHaveLength(1);
      }
    }
  });

  it("uses Scarlet's operations for the dialogue actions", () => {
    expect(dialogueShortcut('dialogue-pass', library)).toBe('first-cut');
    expect(dialogueShortcut('tighten-pauses-here', library)).toBe('local-pauses');
  });
});
