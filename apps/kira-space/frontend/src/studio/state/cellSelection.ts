import type { ColumnDescriptor } from '@shared/protocol/page';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';

// The only thing crossing between the grid and the cell editor: `views/shared/celleditor/` may not import `views/grid/` (no sideways view imports), so this publication is the seam; other views publish into the same slot.
export interface SelectedCell {
  tabId: string;
  connectionId: string | null;
  /** Encoded NodePath of the tab's target — the override key's second component. */
  path: string;
  /** Index into the page's own `columns`/`chunks`, never a display position. */
  columnIndex: number;
  column: ColumnDescriptor;
  /** Row index within the loaded page, 0-based, as the grid's gutter shows it minus one. */
  row: number;
  /** The decoded server text. `null` means SQL NULL — an empty string is `''`. */
  value: string | null;
  /** Stored value under a staged edit of this cell; absent when nothing is staged. The cell editor
   *  diffs its buffer against it. */
  original?: string | null;
  /** The engine cut this value at MAX_CELL_BYTES; the rest was never fetched. */
  truncated: boolean;
  /** True when `value` is the grid's mask-preview redaction, not the stored value; `readOnlyReasonFor`'s 'masked' arm (views/shared/celleditor/state.ts) reads it first, since toggling the preview off fixes it. Absent means the view has no masking (every publisher but the grid), treated as `false`. */
  masked?: boolean;
  /** Whether the page has a primary key at all — computed once here, since whether a
   *  page has one is grid-only knowledge and `views/shared/celleditor/` may not import `views/grid/`. */
  hasPrimaryKey: boolean;
  /** The server computes a generated column's value, so an UPDATE into one is refused at commit. `readOnlyReasonFor` reads this to block the dock as the grid's `onBeforeEditCell` does; absent means no generated-column concept, treated as `false`. */
  generated?: boolean;
  /** This row is staged for delete now. Republished on change (not only on selection moves) so the dock never offers Save for a row `stageEdit` would silently refuse. */
  pendingDelete?: boolean;
  /** The shown data outlived its connection (useStaleDataStore) — `readOnlyReasonFor` returns
   *  `'connection-lost'` first. */
  stale?: boolean;
  /** Set only by a publisher that can stage a write for this exact cell: `DataGrid.vue` (closing over `stageEdit`) and `KeyValueView.vue` (an S3 object's `Body` row). StreamView.vue and ConsoleResultGrid.vue publish but never set it (viewers); documents publish nothing.
   * Absent forces the panel read-only whatever `readOnlyReasonFor()` says, so a publisher that never sets it stays read-only by default. */
  onEdit?: (newValue: string) => void;
  /** Sibling to `onEdit`, closing over `discardCellEdit(tabId, row, columnName)`: the panel's Revert un-stages a pending edit, not only its buffer. Always set alongside `onEdit`. */
  onRevert?: () => void;
}

export const useCellSelectionStore = defineStore('cellSelection', () => {
  // One record per tab: the view that owns the tab mounts its dock, so the selected cell is per-tab state like the rest (views/*/state.ts runtimes).
  const state = reactive<{ byTab: Record<string, SelectedCell> }>({ byTab: {} });

  function selectedCellFor(tabId: string): SelectedCell | null {
    return state.byTab[tabId] ?? null;
  }

  // Replaces the tab's record wholesale — never mutates the existing object. CellEditorView
  // compares on `cellKey` plus `value`, so an in-place mutation would be invisible to it.
  function publishSelectedCell(cell: SelectedCell): void {
    state.byTab[cell.tabId] = cell;
  }

  /** No cell is selected in this tab: cleared selection, a row/column selection without a single cell, a page that no longer reaches the index, or a closed tab (state/tabs.ts's four close paths). */
  function clearSelectedCellFor(tabId: string): void {
    delete state.byTab[tabId];
  }

  /** Drops every selection whose tab id matches, e.g. a window's tabs for one finished session. */
  function clearSelectedCellsWhere(match: (tabId: string) => boolean): void {
    for (const tabId of Object.keys(state.byTab)) {
      if (match(tabId)) delete state.byTab[tabId];
    }
  }

  return {
    ...toRefs(state),
    selectedCellFor,
    publishSelectedCell,
    clearSelectedCellFor,
    clearSelectedCellsWhere,
  };
});

/** Stable identity of a selection, for `data-cell-key` and for change detection. */
export function cellKey(cell: SelectedCell): string {
  return `${cell.tabId}:${cell.row}:${cell.column.name}`;
}
