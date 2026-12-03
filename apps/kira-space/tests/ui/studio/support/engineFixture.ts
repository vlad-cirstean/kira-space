import type { ConnectionSummary } from '@shared/domain/connection';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, PortSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';

/** One `treeChildren` expand step: mariadb and mongo expand one level (root, database), postgres two (plus the `app` schema). */
export interface TreeExpandStep {
  path: string;
  children: readonly unknown[];
}

/** The connect + tree-expand boilerplate shared by every engine fixture's `connectAndExpandControl`. */
export function connectAndExpandControl(
  connectionId: string,
  serverVersion: string,
  caps: unknown,
  expandSteps: readonly TreeExpandStep[],
): ControlSnapshot[] {
  return [
    {
      channel: IPC.connectionsConnect,
      args: { id: connectionId },
      response: {
        connectionId,
        status: 'connected',
        serverVersion,
        error: null,
        since: 1735689600000,
        caps,
      },
    },
    ...expandSteps.map((step) => ({
      channel: IPC.treeChildren,
      args: { connectionId, path: step.path, refresh: false },
      response: { nodes: step.children, source: 'server', truncated: false },
    })),
  ];
}

/** The tabular-page envelope for `orderItemsPage`: mariadb varies the rows, postgres the page size. */
export function orderItemsPage(
  columns: ColumnDescriptor[],
  rows: (string | null)[][],
  pageSize: number,
) {
  return {
    kind: 'tabular' as const,
    columns,
    rows,
    position: {
      offset: 0,
      pageSize,
      hasMore: false,
      nextToken: null,
      prevToken: null,
      strategy: 'keyset' as const,
    },
    truncatedCells: 0,
  };
}

/** One `data.read` snapshot `orderItemsFixture` mocks; engines differ only in `filter`/`pageSize`/`rows`. */
export interface OrderItemsRead {
  filter: string | null;
  pageSize: number;
  rows: (string | null)[][];
}

/** Connects, expands, and opens `order_items`'s describe plus its reads, generalised over each engine's connect config, path, meta and read list; mongo's `widgetsFixture` opens a document collection, a different page kind. */
export function orderItemsFixture(
  connectionId: string,
  serverVersion: string,
  caps: unknown,
  expandSteps: readonly TreeExpandStep[],
  orderItemsPath: string,
  orderItemsMeta: unknown,
  columns: ColumnDescriptor[],
  reads: readonly OrderItemsRead[],
): { control: ControlSnapshot[]; port: PortSnapshot[] } {
  return {
    control: [
      ...connectAndExpandControl(connectionId, serverVersion, caps, expandSteps),
      {
        channel: IPC.treeDescribe,
        args: { connectionId, path: orderItemsPath, refresh: false, tabId: null },
        response: { meta: orderItemsMeta, source: 'server' },
      },
    ],
    port: reads.map((r) => ({
      op: DATA_OP.read,
      payload: {
        connectionId,
        path: orderItemsPath,
        projection: null,
        filter: r.filter,
        sort: null,
        pageSize: r.pageSize,
        cursor: { mode: 'offset', offset: 0 },
      },
      response: {
        kind: 'read',
        page: orderItemsPage(columns, r.rows, r.pageSize),
        source: 'server',
      },
    })),
  };
}

/** A plausible `ConnectionSummary` for a new connection; engines differ only in `kind`, `port`, `database` and `username`. */
export function connectionSummary(
  kind: ConnectionSummary['kind'],
  port: number,
  database: string,
  username: string,
  id: string,
  name: string,
  color: ConnectionSummary['color'],
): ConnectionSummary {
  return {
    file: 'fixture.yaml',
    id,
    name,
    kind,
    color,
    mode: 'fields',
    readOnly: false,
    host: '127.0.0.1',
    port,
    database,
    username,
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
    explainThresholdRows: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    mcpReview: { read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' },
    mcpMaskedMode: 'inherit',
    mcpStatementTimeoutSec: 10,
    mcpTables: null,
    maskReviewOn: false,
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
  };
}
