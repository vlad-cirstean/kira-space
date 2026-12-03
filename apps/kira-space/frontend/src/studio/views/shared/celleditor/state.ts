import { defineStore } from 'pinia';
import { reactive } from 'vue';
import type { SelectedCell } from '../../../state/cellSelection';
import { useConnectionsStore } from '../../../state/connections';
import type { CellFormat } from './formats';

/** Adds: 'no-primary-key' (no row identity); 'value-truncated' (buffer holds the first 64 KB, so committing would
 *  overwrite the full value; refused); 'masked' (preview shows a redaction; checked first: the one reason fixable by
 *  turning preview off); 'generated-column' and 'pending-delete' (the grid's `onBeforeEditCell`/`stageEdit` refuse
 *  these). */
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
  // Session-only, never persisted: not tabs.state_json, not settings, not SQLite. A `\0`
  // separator because a connection id is a UUID but a path segment can legitimately contain `:`
  // and `/`.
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

  /** connection-read-only wins, so forced case is always the visible one. `null` means the
   * cell is genuinely editable in the grid — the panel itself stays read-only regardless
   *  (D4), but no chip is shown for it. */
  function readOnlyReasonFor(cell: SelectedCell): ReadOnlyReason | null {
    if (cell.stale) return 'connection-lost';
    if (cell.masked) return 'masked';
    const record = useConnectionsStore().connectionRecord(cell.connectionId);
    if (record?.readOnly) return 'connection-read-only';
    // F3: same order the grid gate uses (onBeforeEditCell: !canEditTable() || isDeleted, then
    // generated, then truncated) — connection-read-only above is canEditTable()'s own veto.
    if (cell.pendingDelete) return 'pending-delete';
    if (cell.generated) return 'generated-column';
    if (cell.truncated) return 'value-truncated';
    if (!cell.hasPrimaryKey) return 'no-primary-key';
    return null;
  }

  return { overrideFor, setOverride, readOnlyReasonFor };
});
