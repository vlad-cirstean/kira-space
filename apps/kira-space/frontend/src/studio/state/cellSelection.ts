import type { ColumnDescriptor } from '@shared/protocol/page';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';

// The only seam between grid and cell editor: `views/shared/celleditor/` may not import
// `views/grid/`, so views publish into this slot.
export interface SelectedCell {
  tabId: string;
  connectionId: string | null;
  /** Encoded NodePath of the tab's target, the override key's second component. */
  path: string;
  /** Index into the page's own `columns`/`chunks`, never a display position. */
  columnIndex: number;
  column: ColumnDescriptor;
  /** Row index within the loaded page, 0-based (the gutter number minus one). */
  row: number;
  /** Decoded server text; `null` means SQL NULL, an empty string is `''`. */
  value: string | null;
  /**
   * Stored value under a staged edit of this cell, absent when nothing is staged; the editor diffs
   * against it.
   */
  original?: string | null;
  /** The engine cut this value at MAX_CELL_BYTES; the rest was never fetched. */
  truncated: boolean;
  /**
   * True when `value` is the mask-preview redaction; `readOnlyReasonFor`'s 'masked' arm reads it
   * first. Absent means no masking, as `false`.
   */
  masked?: boolean;
  /**
   * Whether the page has a primary key: grid-only knowledge, computed here since `celleditor/` may
   * not import `views/grid/`.
   */
  hasPrimaryKey: boolean;
  /**
   * The server computes a generated column, so an UPDATE into one is refused at commit; absent
   * means no such concept, as `false`.
   */
  generated?: boolean;
  /**
   * This row is staged for delete. Republished on change so the dock never offers Save for a row
   * `stageEdit` would refuse.
   */
  pendingDelete?: boolean;
  /**
   * The shown data outlived its connection; `readOnlyReasonFor` returns `'connection-lost'` first.
   */
  stale?: boolean;
  /**
   * Set only by a publisher that can stage a write for this cell (`DataView.vue`,
   * `KeyValueView.vue`'s S3 `Body` row). Absent forces the panel read-only.
   */
  onEdit?: (newValue: string) => void;
  /**
   * Sibling to `onEdit` over `discardCellEdit`: Revert un-stages the pending edit, not only the
   * buffer. Set alongside `onEdit`.
   */
  onRevert?: () => void;
}

export const useCellSelectionStore = defineStore('cellSelection', () => {
  // One record per tab: the owning view mounts its dock, so the selected cell is per-tab state.
  const state = reactive<{ byTab: Record<string, SelectedCell> }>({ byTab: {} });

  function selectedCellFor(tabId: string): SelectedCell | null {
    return state.byTab[tabId] ?? null;
  }

  // Replaces the record wholesale, never mutates: CellEditorView compares on `cellKey` plus
  // `value`, so in-place mutation would go unseen.
  function publishSelectedCell(cell: SelectedCell): void {
    state.byTab[cell.tabId] = cell;
  }

  /**
   * No cell selected: cleared, a row/column selection, a page that no longer reaches the index, or
   * a closed tab.
   */
  function clearSelectedCellFor(tabId: string): void {
    delete state.byTab[tabId];
  }

  /** Drops every selection whose tab id matches. */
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
