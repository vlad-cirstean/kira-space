// Search-match/current-match `setCellCssStyles` hash arithmetic, shared with ConsoleSlickGrid.vue.
// Pure: callers pass their column-name/visibility/display-position mapping as callbacks.
export type EdgeHash = Record<number, Record<string, string>>;

/**
 * Two `setCellCssStyles` hashes (every match, and the current one if any) from a flat match list.
 * `columnNameAt` resolves a column index to the SlickGrid column id, `isVisibleColumn` filters
 * hidden columns (always true for a console result), `toDisplayPosition` maps a page row to the
 * display position `setCellCssStyles` addresses (identity while unfiltered).
 */
export function searchCellLayers(
  matches: readonly { row: number; col: number }[],
  currentIndex: number,
  columnNameAt: (col: number) => string | undefined,
  isVisibleColumn: (name: string) => boolean,
  toDisplayPosition: (row: number) => number,
  matchClass: string,
  currentClass: string,
): [EdgeHash, EdgeHash] {
  const matchHash: EdgeHash = {};
  const currentHash: EdgeHash = {};
  for (const m of matches) {
    const name = columnNameAt(m.col);
    if (!name || !isVisibleColumn(name)) continue;
    const pos = toDisplayPosition(m.row);
    matchHash[pos] ??= {};
    (matchHash[pos] as Record<string, string>)[name] = matchClass;
  }
  const current = currentIndex >= 0 ? matches[currentIndex] : undefined;
  const currentName = current && columnNameAt(current.col);
  if (current && currentName && isVisibleColumn(currentName)) {
    currentHash[toDisplayPosition(current.row)] = { [currentName]: currentClass };
  }
  return [matchHash, currentHash];
}
