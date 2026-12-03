// Pure geometry for the pinned ancestor band: which rows stick and where. DOM-free and Vue-free;
// inputs are the flat row array, the scroll offset and the row height.

/** All the band needs from a row. TreeRowVm satisfies it structurally. */
export interface StickyRowLike {
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
}

export interface StickySlot<T> {
  row: T;
  /** Index in the flat row array; band rows are real rows. */
  index: number;
  /** Offset from the top of the scrollport, in px. Negative while a header is being pushed out
   * by the next section. */
  top: number;
}

/** Connection + database + schema. Deeper ancestors (a group folder) are not worth a third
 * of a narrow panel; the outermost levels are the ones that answer "where am I". */
export const STICKY_MAX_ROWS = 3;

interface Candidate<T> {
  row: T;
  index: number;
  /** Viewport-relative px offset of the first row past this candidate's own subtree —
   *  `Number.POSITIVE_INFINITY` when the subtree runs to the end of the list. */
  boundaryY: number;
}

function subtreeBoundaryIndex<T extends StickyRowLike>(
  rows: readonly T[],
  fromIndex: number,
  depth: number,
): number {
  for (let i = fromIndex + 1; i < rows.length; i++) {
    if (rows[i].depth <= depth) return i;
  }
  return rows.length;
}

// Ancestors of `anchorIndex`, outermost first: walk back for the nearest preceding row at each
// shallower depth.
function ancestorsOf<T extends StickyRowLike>(
  rows: readonly T[],
  anchorIndex: number,
): { row: T; index: number }[] {
  const anchor = rows[anchorIndex];
  const out: { row: T; index: number }[] = [];
  let wantDepth = anchor.depth - 1;
  for (let i = anchorIndex - 1; i >= 0 && wantDepth >= 0; i--) {
    if (rows[i].depth === wantDepth) {
      out.push({ row: rows[i], index: i });
      wantDepth--;
    }
  }
  out.reverse();
  return out;
}

function slotTopFor(k: number, keptCount: number, boundaryY: number, rowHeight: number): number {
  return Math.min(k * rowHeight, boundaryY - (keptCount - k) * rowHeight);
}

export function stickyBand<T extends StickyRowLike>(
  rows: readonly T[],
  scrollTop: number,
  rowHeight: number,
  maxRows: number = STICKY_MAX_ROWS,
): StickySlot<T>[] {
  if (rows.length === 0 || rowHeight <= 0 || maxRows <= 0) return [];
  const anchorIndex = Math.min(Math.max(Math.floor(scrollTop / rowHeight), 0), rows.length - 1);
  const anchor = rows[anchorIndex];

  const chain = ancestorsOf(rows, anchorIndex);
  // The anchor joins the chain only when it is an expanded parent; otherwise nothing sits under it.
  if (anchor.hasChildren && anchor.expanded) chain.push({ row: anchor, index: anchorIndex });
  const capped = chain.slice(0, maxRows);
  if (capped.length === 0) return [];

  const candidates: Candidate<T>[] = capped.map(({ row, index }) => {
    const boundaryIndex = subtreeBoundaryIndex(rows, index, row.depth);
    const boundaryY =
      boundaryIndex >= rows.length
        ? Number.POSITIVE_INFINITY
        : boundaryIndex * rowHeight - scrollTop;
    return { row, index, boundaryY };
  });

  // Kept candidates form a prefix: deeper ones rise at least a row more than their pinned slot, so
  // once one has not passed its slot none deeper has. Try the full count down to zero.
  for (let kept = candidates.length; kept >= 0; kept--) {
    let allPassed = true;
    for (let k = 0; k < kept; k++) {
      const naturalTop = candidates[k].index * rowHeight - scrollTop;
      const slotTop = slotTopFor(k, kept, candidates[k].boundaryY, rowHeight);
      if (!(naturalTop < slotTop)) {
        allPassed = false;
        break;
      }
    }
    if (allPassed) {
      return candidates.slice(0, kept).map((c, k) => ({
        row: c.row,
        index: c.index,
        top: slotTopFor(k, kept, c.boundaryY, rowHeight),
      }));
    }
  }
  return [];
}

/** Room a reveal must leave above `index` so the row clears the band: `min(depth, maxRows) *
 * rowHeight`. */
export function stickyInsetFor(
  rows: readonly StickyRowLike[],
  index: number,
  rowHeight: number,
  maxRows: number = STICKY_MAX_ROWS,
): number {
  const row = rows[index];
  if (!row) return 0;
  return Math.min(row.depth, maxRows) * rowHeight;
}
