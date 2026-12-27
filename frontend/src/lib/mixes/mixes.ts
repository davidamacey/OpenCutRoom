// Mixes are the engine's branches: versions of one project, each with its own shape.
import type { ScarletClient } from '@scarlet/shared';
import { AspectPreset, ASPECT_PRESETS, type Project } from '@scarlet/timeline';

export type Branch = Awaited<ReturnType<ScarletClient['branches']>>['branches'][number];

/** A mix as the bar shows it. */
export type Mix = Omit<Branch, 'duration'> & { duration?: number | null };

export const MAIN_MIX = 'main';

/** The shapes a mix can be made in. */
export const SHAPES = AspectPreset.options.filter((a) => a in ASPECT_PRESETS);

export const mixLabel = (branch: Pick<Branch, 'name'>): string =>
  branch.name === MAIN_MIX ? 'Main' : branch.name;

/** A free name for a new mix of this shape. Names are unique whatever their case. */
export function mixName(shape: string, branches: readonly Pick<Branch, 'name'>[]): string {
  const taken = new Set(branches.map((b) => b.name.toLowerCase()));
  let name = shape;
  for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${shape} ${n}`;
  return name;
}

type Current = Pick<Project, 'id' | 'head' | 'branch'>;

/**
 * The mixes as an engine event lists them, which is without lengths: each keeps the one read before while its head is
 * the same. One with none is to be read (`null` is one the engine had no length for).
 */
export function mergeMixes(known: readonly Mix[], listed: readonly Branch[]): Mix[] {
  return listed.map((branch) => ({
    ...branch,
    duration: known.find((k) => k.name === branch.name && k.head === branch.head)?.duration,
  }));
}

/** Make a mix of `shape` from the main cut and open it. Returns its name. */
export async function createMix(
  engine: Pick<ScarletClient, 'switchBranch'>,
  project: Current,
  branches: readonly Pick<Branch, 'name' | 'head'>[],
  shape: (typeof SHAPES)[number]
): Promise<string> {
  const current = project.branch ?? MAIN_MIX;
  // The open mix's head is the project's; the list may be from before its last save.
  const main =
    current === MAIN_MIX ? project.head : branches.find((b) => b.name === MAIN_MIX)?.head;
  const name = mixName(shape, branches);
  await engine.switchBranch(
    project.id,
    name,
    project.head ?? null,
    current,
    // With no saved edit yet there is no version to name: the engine starts from the footage on screen.
    main ?? null,
    { aspect: shape }
  );
  return name;
}

export async function openMix(
  engine: Pick<ScarletClient, 'switchBranch'>,
  project: Current,
  name: string
): Promise<void> {
  await engine.switchBranch(project.id, name, project.head ?? null, project.branch ?? MAIN_MIX);
}
