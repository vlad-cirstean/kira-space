import { SlickRange } from 'slickgrid';

// views/console/ needs this type too (biome.json forbids views/console/** importing
// views/grid/**); views/grid/state.ts re-exports it.
export type Selection =
  | { kind: 'cell'; row: number; col: number }
  | { kind: 'range'; anchorRow: number; anchorCol: number; row: number; col: number }
  | { kind: 'row'; rows: number[] }
  | { kind: 'column'; cols: number[] };

// Pure functions, unit-testable without a DOM. `SlickHybridSelectionModel` owns the geometry
// (`SlickRange[]` in *display-position* space, since SlickGrid indexes the `CustomDataView`);
// `Selection` (state.ts) carries the `kind` that copy, the menus, the cell-editor publish and Delete
// branch on, with *page-row* fields. SlickGridHost.vue translates between them via dataSource.ts's
// `rowAtDisplayPosition`/`displayPositionOf`; these functions are position/page-row agnostic.
//
// `Selection.col`/`.anchorCol` are *display* column indices; a `SlickRange`'s `cell` fields are
// column *array* indices including the gutter at 0: offset `+1`, named once here.
const GUTTER_OFFSET = 1;

/** Does the selection already cover this cell? Shared by onGutterContextMenu and
 *  SlickGridHost.vue's onCellContextMenu (a right-click replaces the selection or acts on it). */
export function selectionCovers(
  sel: Selection | null | undefined,
  row: number,
  displayCol: number,
): boolean {
  if (!sel) return false;
  switch (sel.kind) {
    case 'row':
      return sel.rows.includes(row);
    case 'column':
      return sel.cols.includes(displayCol);
    case 'range':
      return (
        row >= sel.anchorRow &&
        row <= sel.row &&
        displayCol >= sel.anchorCol &&
        displayCol <= sel.col
      );
    default:
      return false;
  }
}

/**
 * `SlickRange[]` -> `Selection`:
 * - `pendingKind === 'column'` -> `{ kind: 'column', cols }`, set by the header select-zone handler
 *   just before it pushes ranges into the model and consumed once. `cols` is the union of every
 *   range's column span (ctrl/shift accumulation can produce several ranges).
 * - `rowMode` (`selectionModel.currentSelectionModeIsRow()`) -> `{ kind: 'row', rows: ascending
 *   union }`; `rowsToRanges` builds one range *per row* for a disjoint selection, so this unions.
 * - one range, `isSingleCell()` -> `{ kind: 'cell', row, col }`.
 * - one range, multi-cell -> `{ kind: 'range', anchorRow: fromRow, anchorCol: fromCell, row: toRow,
 *   col: toCell }`. `SlickRange` normalises corners to top-left/bottom-right, so the anchor is
 *   always top-left regardless of drag direction.
 * - empty -> `null`.
 */
export function selectionFromRanges(
  ranges: readonly SlickRange[],
  rowMode: boolean,
  pendingKind: 'column' | null,
): Selection | null {
  if (ranges.length === 0) return null;

  if (pendingKind === 'column') {
    const cols = new Set<number>();
    for (const r of ranges) {
      for (let c = r.fromCell; c <= r.toCell; c++) {
        const col = c - GUTTER_OFFSET;
        if (col >= 0) cols.add(col);
      }
    }
    return { kind: 'column', cols: [...cols].sort((a, b) => a - b) };
  }

  if (rowMode) {
    const rows = new Set<number>();
    for (const r of ranges) {
      for (let row = r.fromRow; row <= r.toRow; row++) rows.add(row);
    }
    return { kind: 'row', rows: [...rows].sort((a, b) => a - b) };
  }

  // enableMultiSelection: false: cell mode never produces more than one range.
  const range = ranges[0];
  if (!range) return null;
  if (range.isSingleCell()) {
    return { kind: 'cell', row: range.fromRow, col: range.fromCell - GUTTER_OFFSET };
  }
  return {
    kind: 'range',
    anchorRow: range.fromRow,
    anchorCol: range.fromCell - GUTTER_OFFSET,
    row: range.toRow,
    col: range.toCell - GUTTER_OFFSET,
  };
}

/**
 * The reverse, used when app code SETS the selection (header select zone, context menus' "replace
 * the selection first", `scrollCellIntoView` from search/FK-nav). `rowCount`/`colCount` are display
 * counts (excluding the gutter), in whatever row space `sel` is in; no row-space translation here.
 */
export function rangesFromSelection(
  sel: Selection,
  rowCount: number,
  colCount: number,
): SlickRange[] {
  const lastCell = colCount; // colCount display columns + the gutter at index 0.
  switch (sel.kind) {
    case 'cell':
      return [new SlickRange(sel.row, sel.col + GUTTER_OFFSET)];
    case 'range':
      return [
        new SlickRange(
          sel.anchorRow,
          sel.anchorCol + GUTTER_OFFSET,
          sel.row,
          sel.col + GUTTER_OFFSET,
        ),
      ];
    case 'row':
      return sel.rows.map((row) => new SlickRange(row, 0, row, lastCell));
    case 'column': {
      // One range per contiguous run, not per column; `selectionFromRanges`' column branch unions
      // every span anyway, so a disjoint (ctrl-accumulated) selection round-trips either way.
      const cols = [...sel.cols].sort((a, b) => a - b);
      const ranges: SlickRange[] = [];
      let i = 0;
      while (i < cols.length) {
        let j = i;
        while (j + 1 < cols.length && cols[j + 1] === (cols[j] as number) + 1) j++;
        ranges.push(
          new SlickRange(
            0,
            (cols[i] as number) + GUTTER_OFFSET,
            Math.max(0, rowCount - 1),
            (cols[j] as number) + GUTTER_OFFSET,
          ),
        );
        i = j + 1;
      }
      return ranges;
    }
    default:
      return [];
  }
}
