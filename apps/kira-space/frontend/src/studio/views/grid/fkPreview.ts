import type { ForeignKeyMeta } from '@shared/domain/tree';
import { newUuid } from '@shared/ids';
import { cellText, isNull, isTruncated, type TypeClass } from '@shared/protocol/page';
import { t } from '@theme/i18n';
import { errorText } from '@workbench/bridge/codedError';
import { data } from '../../bridge/data';
import { firstPageCursor } from '../shared/page/navigation';

// The popover's fetch, decode and state shape; FkPreviewPopover.vue renders it.

interface PreviewColumn {
  name: string;
  dataType: string;
  typeClass: TypeClass;
  /** Part of the FK edge's referencedColumns — badged in the popover. */
  isTarget: boolean;
  isPrimaryKey: boolean;
}

interface PreviewRow {
  values: { text: string; isNull: boolean; truncated: boolean }[];
}

export type FkPreviewState =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ready'; columns: PreviewColumn[]; rows: PreviewRow[]; hasMore: boolean };

/**
 * Popover bookkeeping: `cancelled` drops a response landing after close (server cancel is
 * best-effort); `opId` is set synchronously so close can `control.opsCancel(opId)`.
 */
export interface PreviewSignal {
  cancelled: boolean;
  opId: string | null;
}

const PREVIEW_ROW_LIMIT = 1;

/**
 * One tab-free `data.read` against the FK target scoped to `filter`. `tabId: sourceTabId` is
 * attribution only; no `beginOp`, status or stop-button write.
 */
export async function fetchReferencedRow(
  connectionId: string,
  sourceTabId: string,
  entry: ForeignKeyMeta,
  filter: string,
  signal: PreviewSignal,
): Promise<FkPreviewState> {
  const opId = newUuid();
  signal.opId = opId;
  try {
    const response = await data.read({
      opId,
      tabId: sourceTabId,
      connectionId,
      path: entry.referencedPath,
      projection: null,
      filter,
      sort: null,
      // pageSize 10 is the floor: ReadRequestWire.Validate rejects any value outside 10 | 100 |
      // 1000 | 10000 with E_QUERY.
      pageSize: 10,
      cursor: firstPageCursor(),
    });
    if (signal.cancelled) return { status: 'loading' };
    const page = response.page;
    if (page.kind !== 'tabular') {
      return {
        status: 'error',
        message: t('studio.grid.fkPreview.unexpectedPage.error', { kind: page.kind }),
      };
    }
    const targetColumns = new Set(entry.referencedColumns);
    const columns: PreviewColumn[] = page.columns.map((c) => ({
      name: c.name,
      dataType: c.dataType,
      typeClass: c.typeClass,
      isTarget: targetColumns.has(c.name),
      isPrimaryKey: c.isPrimaryKey,
    }));
    const decoder = new TextDecoder();
    const rowLimit = Math.min(page.rowCount, PREVIEW_ROW_LIMIT);
    const rows: PreviewRow[] = [];
    for (let row = 0; row < rowLimit; row++) {
      rows.push({
        values: page.chunks.map((chunk) => ({
          text: isNull(chunk, row) ? '' : cellText(chunk, row, decoder),
          isNull: isNull(chunk, row),
          truncated: isTruncated(chunk, row),
        })),
      });
    }
    return { status: 'ready', columns, rows, hasMore: page.rowCount > PREVIEW_ROW_LIMIT };
  } catch (err) {
    if (signal.cancelled) return { status: 'loading' };
    return { status: 'error', message: errorText(err) };
  }
}
