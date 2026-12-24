import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import type { ControlSnapshot, PortSnapshot } from '../../../ipc/support/types';
import { IPC } from '../../support/ipcChannels';
import { connectAndExpand } from './connect';
import { newConnectionControl, postgresCreateArgs } from './connectionArgs';
import {
  APP_CHILDREN,
  APP_PATH,
  connectAndExpandControl,
  postgresConnectionSummary,
} from './postgresFixture';
import { findRow } from './tree';

// The 1000 x 61 grid the SlickGrid specs scroll.
export const CONNECTION_ID = 'conn-slick-spike';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Slick Spike DB', 'magenta');
export const SPIKE_GRID_PATH = `${APP_PATH}/table:spike_grid`;
export const ROW_COUNT = 1000;
const TEXT_COLUMNS = 57; // 60 data columns, 61 with the gutter

function spikeGridColumns(): ColumnDescriptor[] {
  const cols: ColumnDescriptor[] = [
    {
      name: 'id',
      dataType: 'integer',
      typeClass: 'number',
      nullable: false,
      isPrimaryKey: true,
      generated: false,
    },
    {
      name: 'active',
      dataType: 'boolean',
      typeClass: 'boolean',
      nullable: false,
      isPrimaryKey: false,
      generated: false,
    },
    {
      name: 'created_at',
      dataType: 'timestamp',
      typeClass: 'temporal',
      nullable: false,
      isPrimaryKey: false,
      generated: false,
    },
  ];
  for (let j = 1; j <= TEXT_COLUMNS; j++) {
    cols.push({
      name: `col${j}`,
      dataType: 'text',
      typeClass: 'text',
      nullable: false,
      isPrimaryKey: false,
      generated: false,
    });
  }
  return cols;
}

function spikeGridRow(i: number): (string | null)[] {
  const row: (string | null)[] = [
    String(i),
    i % 2 === 0 ? 'true' : 'false',
    '2024-01-15T10:23:45Z',
  ];
  for (let j = 1; j <= TEXT_COLUMNS; j++) row.push(`row ${i} col ${j}`);
  return row;
}

function spikeGridRows(count: number): (string | null)[][] {
  return Array.from({ length: count }, (_, i) => spikeGridRow(i));
}

function spikeGridMeta() {
  const columns = [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'active',
      position: 2,
      dataType: 'boolean',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'created_at',
      position: 3,
      dataType: 'timestamp',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ];
  for (let j = 1; j <= TEXT_COLUMNS; j++) {
    columns.push({
      name: `col${j}`,
      position: j + 3,
      dataType: 'text',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    });
  }
  return {
    path: SPIKE_GRID_PATH,
    kind: 'table' as const,
    name: 'spike_grid',
    qualifiedName: 'app.spike_grid',
    columns,
    primaryKey: ['id'],
    foreignKeys: [],
    referencedBy: [],
    indexes: [
      {
        name: 'spike_grid_pkey',
        columns: ['id'],
        unique: true,
        primary: true,
        method: 'btree',
        partial: false,
      },
    ],
    rowEstimate: ROW_COUNT,
    comment: null,
  };
}

const APP_CHILDREN_WITH_SPIKE_GRID = [
  ...APP_CHILDREN,
  {
    kind: 'table',
    name: 'spike_grid',
    path: SPIKE_GRID_PATH,
    hasChildren: false,
    detail: `~${ROW_COUNT} rows`,
  },
];

function readSnapshot(pageSize: number): PortSnapshot {
  return {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: SPIKE_GRID_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: spikeGridColumns(),
        rows: spikeGridRows(pageSize),
        position: {
          offset: 0,
          pageSize,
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

export const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(postgresCreateArgs('Slick Spike DB'), CONNECTION_SUMMARY),
  ...connectAndExpandControl(CONNECTION_ID).map((snap) =>
    snap.channel === IPC.treeChildren && (snap.args as { path?: string })?.path === APP_PATH
      ? {
          ...snap,
          response: { nodes: APP_CHILDREN_WITH_SPIKE_GRID, source: 'server', truncated: false },
        }
      : snap,
  ),
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: SPIKE_GRID_PATH, refresh: false, tabId: null },
    response: { meta: spikeGridMeta(), source: 'server' },
  },
];

export const PORT: PortSnapshot[] = [readSnapshot(100), readSnapshot(1000)];

export async function connectAndOpenSpikeGrid(
  page: UiPage,
  readySelector = `[data-testid="data-grid"] ${part('grid-cell')}`,
): Promise<void> {
  await connectAndExpand(page, 'Slick Spike DB');

  const row = await findRow(page, SPIKE_GRID_PATH);
  await row.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await page.click('[data-testid="page-size-1000"]');
  await expect
    .poll(async () => page.locator(readySelector).count(), { timeout: 15_000 })
    .toBeGreaterThan(0);
}
