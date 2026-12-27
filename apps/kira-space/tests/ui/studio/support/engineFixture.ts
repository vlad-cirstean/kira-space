import type { ConnectionSummary } from '@shared/domain/connection';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';

export interface TreeExpandStep {
  path: string;
  children: readonly unknown[];
}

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

export function readPayload(
  connectionId: string,
  path: string,
  filter: string | null = null,
  pageSize = 100,
) {
  return {
    connectionId,
    path,
    projection: null,
    filter,
    sort: null,
    pageSize,
    cursor: { mode: 'offset' as const, offset: 0 },
  };
}

export function readSnapshot(
  connectionId: string,
  path: string,
  page: LogicalPage,
  filter: string | null = null,
  pageSize = 100,
): PortSnapshot {
  return {
    op: DATA_OP.read,
    payload: readPayload(connectionId, path, filter, pageSize),
    response: { kind: 'read', page, source: 'server' },
  };
}

export interface OrderItemsRead {
  filter: string | null;
  pageSize: number;
  rows: (string | null)[][];
}

/**
 * Connects, expands, and opens `order_items`'s describe plus its reads, generalised over each
 * engine's connect config.
 */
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
    port: reads.map((r) =>
      readSnapshot(
        connectionId,
        orderItemsPath,
        orderItemsPage(columns, r.rows, r.pageSize),
        r.filter,
        r.pageSize,
      ),
    ),
  };
}

export function connectionSummary(
  kind: ConnectionSummary['kind'],
  port: ConnectionSummary['port'],
  database: string | null,
  username: string | null,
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

/** The replies to one commit of `ops`: the write, then the page invalidation. */
export function commitSnapshots(
  connectionId: string,
  path: string,
  ops: unknown[],
): PortSnapshot[] {
  return [
    {
      op: DATA_OP.mutate,
      payload: { connectionId, path, ops },
      response: { kind: 'mutate', affectedRows: 1 },
    },
    {
      op: DATA_OP.invalidate,
      payload: { connectionId, path, scope: 'pages' },
      response: { kind: 'invalidate' },
    },
  ];
}
