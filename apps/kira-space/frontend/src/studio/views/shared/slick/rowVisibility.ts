// Split from grid/slick/rowValues.ts: these have no dependency on grid-specific state, which
// views/console/** must not import (biome.json noRestrictedImports).

/** While filtering, column-scoped ops (copy column values, column-selection copy) walk only the
 *  *visible* rows; copying every loaded row from a grid showing 12 would paste a silent mismatch. */
export function rowsForColumnOps(
  displayRows: readonly number[] | null,
  rowCount: number,
): number[] {
  return displayRows ? [...displayRows] : Array.from({ length: rowCount }, (_, i) => i);
}

/** The same rule for a `range` selection: its corners (`anchorRow`/`row`) are page rows spanning a
 *  contiguous block, which under a "hide non-matching rows" filter would sweep hidden rows into
 *  copy/delete. Ascending; `r0`/`r1` may arrive in either order (raw corners, not a normalised
 *  range). */
export function visibleRowsInSpan(
  displayRows: readonly number[] | null,
  r0: number,
  r1: number,
): number[] {
  const lo = Math.min(r0, r1);
  const hi = Math.max(r0, r1);
  if (!displayRows) {
    return Array.from({ length: hi - lo + 1 }, (_, i) => lo + i);
  }
  return displayRows.filter((r) => r >= lo && r <= hi);
}
