// The `/` skill menu of the message box (contracts/scarlet.md §3.7, §7). The command parser and the built-in
// commands are Scarlet's (`@scarlet/shared`); the listing follows Scarlet's web app.
import {
  BUILT_IN_COMMANDS,
  commandGuides,
  dialogueShortcut,
  skillCommands,
  type Skill,
} from '@scarlet/shared';

export interface SkillEntry {
  id: string;
  name: string;
  description: string;
  favorite: boolean;
}

export type SkillToken = ReturnType<typeof skillCommands>[number];

/**
 * The commands the menu offers: every enabled skill, plus each of Scarlet's built-in commands through the skill that
 * guides it (unless a skill already goes by that name). Favourites first, then by name.
 */
export function skillEntries(library: readonly Skill[]): SkillEntry[] {
  const entries: SkillEntry[] = library
    .filter((s) => s.enabled)
    .map((s) => ({
      id: s.id,
      name: s.name,
      description: s.description,
      favorite: s.favorite === true,
    }));
  for (const command of BUILT_IN_COMMANDS) {
    if (library.some((s) => s.name === command.name)) continue;
    const guide = commandGuides(command.name, library).sort((a, b) =>
      a.name.localeCompare(b.name)
    )[0];
    if (guide) {
      const { name, description } = command;
      entries.push({ id: guide.id, name, description, favorite: false });
    }
  }
  return entries.sort(
    (a, b) => Number(b.favorite) - Number(a.favorite) || a.name.localeCompare(b.name)
  );
}

/** The command the caret is in, if any. */
export function skillTokenAt(draft: string, caret: number): SkillToken | undefined {
  return skillCommands(draft).find((t) => t.start < caret && caret <= t.end);
}

/** Entries matching what follows the slash: names that start with it first, so Enter picks the one being typed. */
export function filterSkills(entries: readonly SkillEntry[], query: string): SkillEntry[] {
  const q = query.toLowerCase();
  return entries
    .filter((e) => e.name.includes(q) || e.description.toLowerCase().includes(q))
    .sort((a, b) => Number(b.name.startsWith(q)) - Number(a.name.startsWith(q)));
}

/** The draft with the command under the caret completed, and where the caret goes. */
export function insertCommand(
  draft: string,
  token: SkillToken,
  name: string
): { text: string; caret: number } {
  const head = `${draft.slice(0, token.start)}/${name} `;
  const tail = draft.slice(token.end).replace(/^ /, '');
  return { text: head + tail, caret: head.length };
}

/** The skill ids to send with a message. Throws when a command names no enabled skill. */
export function skillIdsFor(draft: string, library: readonly Skill[]): string[] {
  const entries = skillEntries(library);
  const ids = new Set<string>();
  for (const { name } of skillCommands(draft)) {
    if (!name) continue;
    const entry = entries.find((e) => e.name === name);
    if (entry) ids.add(entry.id);
    else if (!dialogueShortcut(name, library)) throw new Error(`No enabled skill named /${name}.`);
  }
  return [...ids];
}
