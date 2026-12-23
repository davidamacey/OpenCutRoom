// Undo and redo over the engine's version history: an undo saves a version that reverts an edit, and a redo
// reverts that revert. Which edits still stand is Scarlet's own reading of the chain.
import { historyLineage } from '@scarlet/timeline';

export interface VersionNode {
  version: string;
  parent: string | null;
  revertsVersion?: string;
  /** The change that saved it. */
  changeId?: string | null;
}

/** Whether undo and redo leave a version alone: it set something that is no edit. */
export type Passes = (version: VersionNode) => Promise<boolean>;

const none: Passes = () => Promise.resolve(false);

/** The versions from `head` back to the first, newest first. */
function chain(versions: readonly VersionNode[], head: string): VersionNode[] {
  const index = new Map(versions.map((v) => [v.version, v]));
  const out: VersionNode[] = [];
  const seen = new Set<string>();
  let next = index.get(head);
  while (next && !seen.has(next.version)) {
    seen.add(next.version);
    out.push(next);
    next = next.parent ? index.get(next.parent) : undefined;
  }
  return out;
}

/** The newest edit that still stands. The first version is not one. */
export async function undoTarget(
  versions: readonly VersionNode[],
  head: string,
  passes: Passes = none
): Promise<string | null> {
  const { undone } = historyLineage([...versions], head);
  for (const v of chain(versions, head)) {
    if (!v.parent || v.revertsVersion || undone.has(v.version)) continue;
    if (!(await passes(v))) return v.version;
  }
  return null;
}

/** The newest undo not yet redone. A new edit after an undo ends what can be redone. */
export async function redoTarget(
  versions: readonly VersionNode[],
  head: string,
  passes: Passes = none
): Promise<string | null> {
  const byVersion = new Map(versions.map((v) => [v.version, v]));
  const { undone } = historyLineage([...versions], head);
  for (const entry of chain(versions, head)) {
    if (!entry.revertsVersion) {
      if (await passes(entry)) continue;
      return null;
    }
    // Reverting an edit is an undo, reverting that a redo, and so on.
    let hops = 0;
    for (let v: VersionNode | undefined = entry; v?.revertsVersion; hops++) {
      v = byVersion.get(v.revertsVersion);
    }
    if (hops % 2 === 1 && !undone.has(entry.version)) return entry.version;
  }
  return null;
}
