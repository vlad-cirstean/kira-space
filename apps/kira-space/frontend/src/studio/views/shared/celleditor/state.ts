import { defineStore } from 'pinia';
import { reactive } from 'vue';
import type { SelectedCell } from '../../../state/cellSelection';
import { useConnectionsStore } from '../../../state/connections';
import type { CellFormat } from './formats';

/**
 * Adds `no-primary-key`, `value-truncated` (buffer is the first 64 KB), `masked` (checked first),
 * `generated-column`, `pending-delete`.
 */
export type ReadOnlyReason =
  | 'masked'
  | 'connection-lost'
  | 'connection-read-only'
  | 'value-truncated'
  | 'generated-column'
  | 'pending-delete'
  | 'no-primary-key'
  | 'not-editable-yet';

export const useCellEditorFormatStore = defineStore('cellEditorFormat', () => {
  // Session-only, never persisted. A `\0` separator, as a path segment can contain `:` and `/`.
  const overrides = reactive<Record<string, CellFormat>>({});

  function overrideKey(cell: SelectedCell): string {
    return `${cell.connectionId ?? ''}\0${cell.path}\0${cell.column.name}`;
  }

  function overrideFor(cell: SelectedCell): CellFormat | null {
    return overrides[overrideKey(cell)] ?? null;
  }

  function setOverride(cell: SelectedCell, format: CellFormat | null): void {
    const key = overrideKey(cell);
    if (format === null) delete overrides[key];
    else overrides[key] = format;
  }

  /**
   * connection-read-only wins, so the forced case is the visible one. `null` means editable in the
   * grid.
   */
  function readOnlyReasonFor(cell: SelectedCell): ReadOnlyReason | null {
    if (cell.stale) return 'connection-lost';
    if (cell.masked) return 'masked';
    const record = useConnectionsStore().connectionRecord(cell.connectionId);
    if (record?.readOnly) return 'connection-read-only';
    // Same order as the grid gate (onBeforeEditCell); connection-read-only is canEditTable()'s
    // veto.
    if (cell.pendingDelete) return 'pending-delete';
    if (cell.generated) return 'generated-column';
    if (cell.truncated) return 'value-truncated';
    if (!cell.hasPrimaryKey) return 'no-primary-key';
    return null;
  }

  return { overrideFor, setOverride, readOnlyReasonFor };
});
