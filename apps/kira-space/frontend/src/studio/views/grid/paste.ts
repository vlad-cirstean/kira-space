// Target resolution and cell staging for SlickGridHost.vue's `onPaste`.
import type { TabularPage } from '@shared/protocol/page';
import type { Selection } from '../shared/slick/selection';
import { usePendingChangesStore } from './pendingChanges';
import { pasteTargetRows } from './slick/rowValues';

export interface PasteTarget {
  startCol: number;
  /** Page row for pasted row `ri`; `undefined` or negative skips (a `range` list can run out). */
  rowAt: (ri: number) => number | undefined;
}

/**
 * Every kind uses `range`'s filter-aware mapping: plain `startRow + ri` could write a row the
 * search filter hides.
 */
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

/**
 * Empty pasted field is NULL in a nullable column, `''` where NULL is refused: TSV cannot spell
 * NULL.
 */
function pastedValue(page: TabularPage, name: string, text: string): string | null {
  if (text !== '') return text;
  return page.columns.find((c) => c.name === name)?.nullable ? null : text;
}

/**
 * Stages one clipboard row from `startCol`: `stageEdit` for page rows, `stageInsertValue` for new
 * ones.
 */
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
      // Generated columns are server-computed; staging an UPDATE into one is refused at commit.
      const value = pastedValue(page, name, cols[ci] as string);
      if (value === null) pendingChangesStore.stageNull(tabId, row, name);
      else pendingChangesStore.stageEdit(tabId, row, name, value);
    }
  }
}

/**
 * Stages every pasted cell at `target`, adding rows past `page.rowCount`; returns touched display
 * rows.
 */
export function applyPastedCells(
  tabId: string,
  page: TabularPage,
  columns: readonly string[],
  target: PasteTarget,
  parsed: readonly (readonly string[])[],
): ReadonlySet<number> {
  // Same rule for inserts: drop generated columns.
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
