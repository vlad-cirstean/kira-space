import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, PortSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';
import { WIDE_TABLE_COLUMNS, WIDE_TABLE_ROWS } from './cellEditorCaptures';
import { WIDE_TABLE_PATH } from './postgresFixture';

function wideTableMeta() {
  return {
    path: WIDE_TABLE_PATH,
    kind: 'table',
    name: 'wide_table',
    qualifiedName: 'app.wide_table',
    columns: WIDE_TABLE_COLUMNS.map((c, i) => ({
      name: c.name,
      position: i + 1,
      dataType: c.dataType,
      nullable: c.nullable,
      defaultExpr: null,
      isPrimaryKey: c.isPrimaryKey,
      comment: null,
    })),
    primaryKey: ['id'],
    foreignKeys: [],
    referencedBy: [],
    indexes: [],
    rowEstimate: WIDE_TABLE_ROWS.length,
    comment: null,
  };
}

export function wideTableDescribe(connectionId: string): ControlSnapshot {
  return {
    channel: IPC.treeDescribe,
    args: { connectionId, path: WIDE_TABLE_PATH, refresh: false, tabId: null },
    response: { meta: wideTableMeta(), source: 'server' },
  };
}

/** First page of the wide table; a column subset sets `projection`, `columns` and `rows`. */
export function wideTableRead(
  connectionId: string,
  shape: {
    projection?: string[];
    columns?: ColumnDescriptor[];
    rows?: (string | null)[][];
  } = {},
): PortSnapshot {
  return {
    op: DATA_OP.read,
    payload: {
      connectionId,
      path: WIDE_TABLE_PATH,
      projection: shape.projection ?? null,
      filter: null,
      sort: null,
      pageSize: 100,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: shape.columns ?? WIDE_TABLE_COLUMNS,
        rows: shape.rows ?? WIDE_TABLE_ROWS,
        position: {
          offset: 0,
          pageSize: 100,
          hasMore: false,
          nextToken: null,
          prevToken: null,
          strategy: 'keyset',
        },
        truncatedCells: 0,
      },
      source: 'server',
    },
  };
}
