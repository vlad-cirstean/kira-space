import type { Branch } from '../wire';

export const BRANCH_FOLD_CAP = 5;

export interface FoldInput {
  id: string;
  depth: number;
  temp: boolean;
  keep: boolean;
}

/** Ids shown while folded, and the hidden count; input in `makeBranchRows` order. */
export function foldBranchRows(
  rows: readonly FoldInput[],
  cap = BRANCH_FOLD_CAP,
): { shown: Set<string>; hidden: number } {
  // Ancestor of a row: nearest earlier row with a smaller depth.
  const chainOf = (i: number): number[] => {
    const chain = [i];
    let depth = (rows[i] as FoldInput).depth;
    for (let j = i - 1; j >= 0 && depth > 0; j--) {
      const d = (rows[j] as FoldInput).depth;
      if (d < depth) {
        chain.push(j);
        depth = d;
      }
    }
    return chain;
  };
  const shown = new Set<string>();
  rows.forEach((r, i) => {
    if (r.keep) for (const j of chainOf(i)) shown.add((rows[j] as FoldInput).id);
  });
  rows.forEach((r, i) => {
    if (r.temp || shown.has(r.id)) return;
    const need = chainOf(i)
      .map((j) => (rows[j] as FoldInput).id)
      .filter((id) => !shown.has(id));
    if (shown.size + need.length <= cap) for (const id of need) shown.add(id);
  });
  const first = rows[0];
  if (shown.size === 0 && first) shown.add(first.id);
  return { shown, hidden: rows.length - shown.size };
}

/** A row that always shows: it needs the owner or is live work. */
export function keepShown(b: Branch, hasPr: boolean, sessionLive: boolean): boolean {
  return (
    hasPr ||
    b.dirty.length > 0 ||
    sessionLive ||
    b.setup?.state === 'running' ||
    b.setup?.state === 'failed' ||
    b.worktreeOp !== undefined ||
    !!b.worktreeError ||
    b.rebaseInProgress
  );
}
