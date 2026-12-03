// Pure target resolution and cell staging for SlickGridHost.vue's `onPaste`; the SFC keeps the guards and the clipboard read.
import type { TabularPage } from '@shared/protocol/page';
import type { Selection } from '../shared/slick/selection';
import { usePendingChangesStore } from './pendingChanges';
import { pasteTargetRows } from './slick/rowValues';

export interface PasteTarget {
  startCol: number;
  /** Page row for pasted row `ri`, or `undefined`/negative to skip (a `range` target list can run out before the clipboard). */
  rowAt: (ri: number) => number | undefined;
}

/** Every kind uses the filter-aware mapping `range` uses: plain `startRow + ri` could hit a row the search filter hides (invisible write).
 * `row` kind: clipboard row `ri` maps to the `ri`-th selected row, extras continue into the insert region; `cell`: same walk from one anchor. */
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

/** An empty pasted field is NULL in a nullable column (OQ-GRID-1), `''` where NULL is refused: TSV cannot spell NULL, and `''`
 * breaks a nullable int or timestamp at commit. */
function pastedValue(page: TabularPage, name: string, text: string): string | null {
  if (text !== '') return text;
  return page.columns.find((c) => c.name === name)?.nullable ? null : text;
}

/** Stages one clipboard row at `startCol..`: an existing page row via `stageEdit`, a new one (`isNewRow`) via `stageInsertValue`, skipping generated columns. */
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
      // A generated column is server-computed: pasting into one on an existing row would stage an UPDATE the engine refuses at commit.
      const value = pastedValue(page, name, cols[ci] as string);
      if (value === null) pendingChangesStore.stageNull(tabId, row, name);
      else pendingChangesStore.stageEdit(tabId, row, name, value);
    }
  }
}

/** Stages every pasted cell at `target`; new rows (`row >= page.rowCount`) go via `addInsertRow`/`stageInsertValue`, a staged insert
 * updates in place. Returns touched display rows, reused inserts included. */
export function applyPastedCells(
  tabId: string,
  page: TabularPage,
  columns: readonly string[],
  target: PasteTarget,
  parsed: readonly (readonly string[])[],
): ReadonlySet<number> {
  // Same rule for inserts: a generated column is dropped rather than staged into an insert the server rejects.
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
