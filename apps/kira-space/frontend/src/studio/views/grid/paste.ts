// SlickGridHost.vue's onPaste's pure target-resolution and cell-staging logic, lifted out with
// everything it needs passed in explicitly — never reaching back into the SFC's own reactive scope.
// The SFC keeps the guard clauses, the clipboard read, and these two calls.
import type { TabularPage } from '@shared/protocol/page';
import type { Selection } from '../shared/slick/selection';
import { usePendingChangesStore } from './pendingChanges';
import { pasteTargetRows } from './slick/rowValues';

export interface PasteTarget {
  startCol: number;
  /** The page row a pasted row `ri` (0-based, within the clipboard's own rows) lands on, or
   *  `undefined`/negative to skip it (a `range` paste's own target list can run out before the
   *  clipboard does, `pasteTargetRows`'s own contract). */
  rowAt: (ri: number) => number | undefined;
}

/** Target resolution: every kind goes through the filter/selection-aware mapping `range` uses.
 *  Plain `startRow + ri` arithmetic ignored which rows were selected (a ctrl-click selection of
 *  rows 2, 7, 9 pasted into 2, 3, 4) and could land on a row the active search filter hides,
 *  staging an invisible write.
 *
 *  `row` kind: clipboard row `ri` maps onto the `ri`-th selected row in ascending order. Fewer
 *  clipboard rows than selected rows leave later ones unreached (the caller only calls `rowAt` for
 *  `ri < pastedRowCount`); more continue into the insert region after the last real row, as
 *  `range`'s overflow.
 *
 *  `cell` kind: the same filtered walk as `range`, from the one anchor cell/row, so a multi-row
 *  clipboard pasted from a single cell skips hidden rows. */
export function resolvePasteTarget(
  sel: Extract<Selection, { kind: 'cell' | 'range' | 'row' }>,
  page: TabularPage,
  displayRows: readonly number[] | null,
  pastedRowCount: number,
): PasteTarget {
  if (sel.kind === 'row') {
    const sortedRows = [...sel.rows].sort((a, b) => a - b);
    const lastSelected = sortedRows[sortedRows.length - 1] ?? -1;
    return {
      startCol: 0,
      rowAt: (ri) =>
        ri < sortedRows.length
          ? sortedRows[ri]
          : Math.max(lastSelected + 1, page.rowCount) + (ri - sortedRows.length),
    };
  }
  const startRow = sel.kind === 'range' ? sel.anchorRow : sel.row;
  const startCol = sel.kind === 'range' ? sel.anchorCol : sel.col;
  const targetRows = pasteTargetRows(displayRows, page.rowCount, startRow, pastedRowCount);
  return {
    startCol,
    rowAt: (ri) => targetRows[ri],
  };
}

function columnIsGenerated(page: TabularPage, name: string): boolean {
  return page.columns.find((c) => c.name === name)?.generated ?? false;
}

/** An empty pasted field is NULL in a nullable column (OQ-GRID-1), `''` where NULL is refused.
 *  A pasted TSV cannot spell NULL, and `''` breaks a nullable int or timestamp at commit. */
function pastedValue(page: TabularPage, name: string, text: string): string | null {
  if (text !== '') return text;
  return page.columns.find((c) => c.name === name)?.nullable ? null : text;
}

/** One clipboard row's own cells, staged at `startCol..` — an existing page row via `stageEdit`,
 *  a new one (`isNewRow`) via `stageInsertValue`, skipping a generated column either way. */
function stagePastedRow(
  tabId: string,
  page: TabularPage,
  columns: readonly string[],
  startCol: number,
  row: number,
  isNewRow: boolean,
  insertId: string | undefined,
  cols: readonly string[],
): void {
  const pendingChangesStore = usePendingChangesStore();
  for (let ci = 0; ci < cols.length; ci++) {
    const name = columns[startCol + ci];
    if (!name) continue;
    if (isNewRow) {
      if (insertId && !columnIsGenerated(page, name)) {
        pendingChangesStore.stageInsertValue(
          tabId,
          insertId,
          name,
          pastedValue(page, name, cols[ci] as string),
        );
      }
    } else if (!columnIsGenerated(page, name)) {
      // This branch used to stage unconditionally — the server computes a
      // generated column's value, so an existing-row paste into one staged an UPDATE the engine
      // refuses at commit, the one paste path the doc comment above already (wrongly) claimed
      // skipped it.
      const value = pastedValue(page, name, cols[ci] as string);
      if (value === null) pendingChangesStore.stageNull(tabId, row, name);
      else pendingChangesStore.stageEdit(tabId, row, name, value);
    }
  }
}

/** Stages every pasted cell (`parsed`, one string[] per clipboard row) at `target`'s rows/columns:
 *  an existing page row via `stageEdit`, a new row (`row >= page.rowCount`) via `addInsertRow`/
 *  `stageInsertValue`. A paste onto a display row with a staged insert updates that insert's
 *  `values` in place (`pending.inserts` is positional: `inserts[row - page.rowCount]`). Returns
 *  every display row whose insert (new or reused) this call touched, for the caller's invalidate
 *  pass (a reused insert's `<input>` needs invalidating too). */
export function applyPastedCells(
  tabId: string,
  page: TabularPage,
  columns: readonly string[],
  target: PasteTarget,
  parsed: readonly (readonly string[])[],
): ReadonlySet<number> {
  // The server computes a generated column's value — an explicit paste into one is
  // silently dropped rather than staged into an insert the server would then reject outright.
  const insertColumns = columns.filter((name) => !columnIsGenerated(page, name));
  const insertIds = new Map<number, string>();
  const pendingChangesStore = usePendingChangesStore();
  const pending = pendingChangesStore.pendingFor(tabId);

  for (let ri = 0; ri < parsed.length; ri++) {
    const row = target.rowAt(ri);
    if (row === undefined || row < 0) continue;
    const isNewRow = row >= page.rowCount;
    let insertId = insertIds.get(row);
    if (isNewRow && insertId === undefined) {
      insertId =
        pending?.inserts[row - page.rowCount]?.id ??
        pendingChangesStore.addInsertRow(tabId, insertColumns);
      insertIds.set(row, insertId);
    }
    stagePastedRow(tabId, page, columns, target.startCol, row, isNewRow, insertId, parsed[ri]);
  }
  return new Set(insertIds.keys());
}
