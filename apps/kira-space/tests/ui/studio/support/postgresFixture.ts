import { createHash } from 'node:crypto';
import type { ConnectionSummary } from '@shared/domain/connection';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../../ipc/support/types';
import { MD5_ROWS } from '../../../support/seeds/md5Rows';
import { IPC } from '../../support/ipcChannels';
import { NULLS_AND_UNICODE_COLUMNS, NULLS_AND_UNICODE_ROWS } from './cellEditorCaptures';
import {
  connectAndExpandControl as sharedConnectAndExpandControl,
  connectionSummary as sharedConnectionSummary,
  orderItemsFixture as sharedOrderItemsFixture,
} from './engineFixture';

export const ROOT_CHILDREN = [
  {
    kind: 'database',
    name: 'kira_test',
    path: 'database:kira_test',
    hasChildren: true,
    detail: 'connected',
  },
  { kind: 'database', name: 'postgres', path: 'database:postgres', hasChildren: true },
];

export const DB_CHILDREN = [
  {
    kind: 'schema',
    name: 'analytics',
    path: 'database:kira_test/schema:analytics',
    hasChildren: true,
  },
  { kind: 'schema', name: 'app', path: 'database:kira_test/schema:app', hasChildren: true },
];

const ORDER_ITEMS_COLUMNS: ColumnDescriptor[] = [
  {
    name: 'id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: true,
    generated: false,
  },
  {
    name: 'order_id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: false,
    generated: false,
  },
  {
    name: 'product_id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: false,
    generated: false,
  },
  {
    name: 'quantity',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: false,
    generated: false,
  },
];
const ORDER_ITEMS_ROWS = [
  ['1', '1', '1', '2'],
  ['2', '1', '2', '1'],
  ['3', '2', '1', '5'],
];

export const DB_PATH = 'database:kira_test';
export const APP_PATH = `${DB_PATH}/schema:app`;
export const ANALYTICS_PATH = `${DB_PATH}/schema:analytics`;
export const ORDER_ITEMS_PATH = `${APP_PATH}/table:order_items`;
export const WIDE_TABLE_PATH = `${APP_PATH}/table:wide_table`;
export const ORDERS_PATH = `${APP_PATH}/table:orders`;

export const ANALYTICS_CHILDREN = [
  { kind: 'table', name: 'events', path: `${ANALYTICS_PATH}/table:events`, hasChildren: false },
  {
    kind: 'sequence',
    name: 'events_id_seq',
    path: `${ANALYTICS_PATH}/sequence:events_id_seq`,
    hasChildren: false,
  },
];

export const ORDER_ITEMS_META = {
  path: ORDER_ITEMS_PATH,
  kind: 'table' as const,
  name: 'order_items',
  qualifiedName: 'app.order_items',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: "nextval('app.order_items_id_seq'::regclass)",
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'order_id',
      position: 2,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'product_id',
      position: 3,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'quantity',
      position: 4,
      dataType: 'integer',
      nullable: false,
      defaultExpr: '1',
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [
    {
      name: 'order_items_order_id_fkey',
      columns: ['order_id'],
      referencedPath: `${APP_PATH}/table:orders`,
      referencedColumns: ['id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
    {
      name: 'order_items_product_id_fkey',
      columns: ['product_id'],
      referencedPath: `${APP_PATH}/table:products`,
      referencedColumns: ['id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  referencedBy: [],
  indexes: [
    { name: 'order_items_pkey', columns: ['id'], unique: true, primary: true, method: 'btree' },
    {
      name: 'order_items_order_product_idx',
      columns: ['order_id', 'product_id'],
      unique: true,
      primary: false,
      method: 'btree',
    },
  ],
  rowEstimate: null,
  comment: null,
};

export const POSTGRES_CAPS = {
  tabular: true,
  documents: false,
  keyValue: false,
  stream: false,
  keyBrowser: false,
  defaultPageKind: 'tabular' as const,
  sql: true,
  definition: true,
  describe: true,
  projection: true,
  serverFilter: true,
  exactCount: true,
  pagination: 'keyset' as const,
  foreignKeys: true,
  canInsert: true,
  canUpdate: true,
  canDelete: true,
  writable: true,
  transactions: true,
  cancel: true,
  fileTransfer: false,
};

export const SERVER_VERSION =
  'PostgreSQL 17.11 on x86_64-pc-linux-musl, compiled by gcc (Alpine 15.2.0) 15.2.0, 64-bit';

/** The connect + expand-to-`app` boilerplate every fixture shares; exported for specs needing a custom connect/disconnect/reconnect sequence. */
export function connectAndExpandControl(connectionId: string): ControlSnapshot[] {
  return sharedConnectAndExpandControl(connectionId, SERVER_VERSION, POSTGRES_CAPS, [
    { path: '', children: ROOT_CHILDREN },
    { path: DB_PATH, children: DB_CHILDREN },
    { path: APP_PATH, children: APP_CHILDREN },
  ]);
}

/** A `connectionsDisconnect` snapshot: the connected state's fields with `status`/`serverVersion`/`caps` at their disconnected values. */
export function connectionsDisconnectSnapshot(connectionId: string): ControlSnapshot {
  return {
    channel: IPC.connectionsDisconnect,
    args: { id: connectionId },
    response: {
      connectionId,
      status: 'disconnected',
      serverVersion: null,
      error: null,
      since: 1735689600000,
      caps: null,
    },
  };
}

/** A connectable postgres ConnectionSummary plus the snapshots to connect it, expand to `app.order_items`, and open it at both stock page sizes. */
export function orderItemsFixture(connectionId: string): {
  control: ControlSnapshot[];
  port: PortSnapshot[];
} {
  return sharedOrderItemsFixture(
    connectionId,
    SERVER_VERSION,
    POSTGRES_CAPS,
    [
      { path: '', children: ROOT_CHILDREN },
      { path: DB_PATH, children: DB_CHILDREN },
      { path: APP_PATH, children: APP_CHILDREN },
    ],
    ORDER_ITEMS_PATH,
    ORDER_ITEMS_META,
    ORDER_ITEMS_COLUMNS,
    [
      { filter: null, pageSize: 100, rows: ORDER_ITEMS_ROWS },
      { filter: null, pageSize: 1000, rows: ORDER_ITEMS_ROWS },
    ],
  );
}

export const APP_SCHEMA_COLUMNS_RESPONSE = {
  relations: [
    {
      name: 'order_items',
      kind: 'table' as const,
      columns: ORDER_ITEMS_META.columns,
    },
    {
      name: 'customers',
      kind: 'table' as const,
      columns: [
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
          name: 'name',
          position: 2,
          dataType: 'text',
          nullable: false,
          defaultExpr: null,
          isPrimaryKey: false,
          comment: null,
        },
      ],
    },
  ],
  source: 'server' as const,
};

/** A `treeSchemaColumns` snapshot for `APP_PATH`, for tests wanting column completion from the cache rather than a DDL document. */
export function appSchemaColumnsSnapshot(connectionId: string): ControlSnapshot {
  return {
    channel: IPC.treeSchemaColumns,
    args: { connectionId, path: APP_PATH, refresh: false },
    response: APP_SCHEMA_COLUMNS_RESPONSE,
  };
}

export const COMPOSITE_PK_PATH = `${APP_PATH}/table:composite_pk`;

export const COMPOSITE_PK_COLUMNS: ColumnDescriptor[] = [
  {
    name: 'tenant_id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: true,
    generated: false,
  },
  {
    name: 'entity_id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: true,
    generated: false,
  },
  {
    name: 'name',
    dataType: 'text',
    typeClass: 'text',
    nullable: true,
    isPrimaryKey: false,
    generated: false,
  },
];

export const COMPOSITE_PK_META = {
  path: COMPOSITE_PK_PATH,
  kind: 'table' as const,
  name: 'composite_pk',
  qualifiedName: 'app.composite_pk',
  columns: [
    {
      name: 'tenant_id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'entity_id',
      position: 2,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'name',
      position: 3,
      dataType: 'text',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['tenant_id', 'entity_id'],
  foreignKeys: [],
  referencedBy: [],
  indexes: [
    {
      name: 'composite_pk_pkey',
      columns: ['tenant_id', 'entity_id'],
      unique: true,
      primary: true,
      method: 'btree',
    },
  ],
  rowEstimate: null,
  comment: null,
};

/** Real captures of `app.composite_pk`'s starting 3-row state: (1,1)/(1,2)/(2,1), a 2-column PK with no inbound FK. Callers add their own mutation snapshots, since specs drive different stateful sequences. */
export function compositePkConnectAndOpen(connectionId: string): {
  control: ControlSnapshot[];
  port: PortSnapshot[];
} {
  return {
    control: [
      ...connectAndExpandControl(connectionId),
      {
        channel: IPC.treeDescribe,
        args: { connectionId, path: COMPOSITE_PK_PATH, refresh: false, tabId: null },
        response: { meta: COMPOSITE_PK_META, source: 'server' },
      },
    ],
    port: [
      {
        op: DATA_OP.read,
        payload: {
          connectionId,
          path: COMPOSITE_PK_PATH,
          projection: null,
          filter: null,
          sort: null,
          pageSize: 100,
          cursor: { mode: 'offset', offset: 0 },
        },
        response: {
          kind: 'read',
          page: {
            kind: 'tabular',
            columns: COMPOSITE_PK_COLUMNS,
            rows: [
              ['1', '1', 'tenant 1 / entity 1'],
              ['1', '2', 'tenant 1 / entity 2'],
              ['2', '1', 'tenant 2 / entity 1'],
            ],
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
      },
    ],
  };
}

// database:kira_test/schema:app's full real capture, kept apart from orderItemsFixture() so a spec searching for a different table (e.g. `composite_pk`) gets the whole children list.
export const APP_CHILDREN = [
  {
    kind: 'table',
    name: 'Order Items',
    path: `${APP_PATH}/table:Order%20Items`,
    hasChildren: false,
  },
  {
    kind: 'table',
    name: 'big_rows',
    path: `${APP_PATH}/table:big_rows`,
    hasChildren: false,
    detail: '~1M',
  },
  {
    kind: 'table',
    name: 'composite_pk',
    path: `${APP_PATH}/table:composite_pk`,
    hasChildren: false,
  },
  { kind: 'table', name: 'customers', path: `${APP_PATH}/table:customers`, hasChildren: false },
  { kind: 'table', name: 'employees', path: `${APP_PATH}/table:employees`, hasChildren: false },
  { kind: 'table', name: 'formats', path: `${APP_PATH}/table:formats`, hasChildren: false },
  { kind: 'table', name: 'nested_json', path: `${APP_PATH}/table:nested_json`, hasChildren: false },
  {
    kind: 'table',
    name: 'nulls_and_unicode',
    path: `${APP_PATH}/table:nulls_and_unicode`,
    hasChildren: false,
  },
  { kind: 'table', name: 'order_items', path: ORDER_ITEMS_PATH, hasChildren: false },
  { kind: 'table', name: 'orders', path: `${APP_PATH}/table:orders`, hasChildren: false },
  { kind: 'table', name: 'products', path: `${APP_PATH}/table:products`, hasChildren: false },
  { kind: 'table', name: 'regions', path: `${APP_PATH}/table:regions`, hasChildren: false },
  { kind: 'table', name: 'weird"name', path: `${APP_PATH}/table:weird%22name`, hasChildren: false },
  { kind: 'table', name: 'wide_table', path: `${APP_PATH}/table:wide_table`, hasChildren: false },
  {
    kind: 'view',
    name: 'order_summary',
    path: `${APP_PATH}/view:order_summary`,
    hasChildren: false,
  },
  {
    kind: 'matview',
    name: 'customer_totals',
    path: `${APP_PATH}/matview:customer_totals`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'Order Items_id_seq',
    path: `${APP_PATH}/sequence:Order%20Items_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'customers_id_seq',
    path: `${APP_PATH}/sequence:customers_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'employees_id_seq',
    path: `${APP_PATH}/sequence:employees_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'formats_id_seq',
    path: `${APP_PATH}/sequence:formats_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'invoice_number_seq',
    path: `${APP_PATH}/sequence:invoice_number_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'nested_json_id_seq',
    path: `${APP_PATH}/sequence:nested_json_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'nulls_and_unicode_id_seq',
    path: `${APP_PATH}/sequence:nulls_and_unicode_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'order_items_id_seq',
    path: `${APP_PATH}/sequence:order_items_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'orders_id_seq',
    path: `${APP_PATH}/sequence:orders_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'products_id_seq',
    path: `${APP_PATH}/sequence:products_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'regions_id_seq',
    path: `${APP_PATH}/sequence:regions_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'weird"name_id_seq',
    path: `${APP_PATH}/sequence:weird%22name_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'sequence',
    name: 'wide_table_id_seq',
    path: `${APP_PATH}/sequence:wide_table_id_seq`,
    hasChildren: false,
  },
  {
    kind: 'function',
    name: 'full_name',
    path: `${APP_PATH}/function:full_name`,
    hasChildren: false,
    detail: '(first_name text, last_name text)',
  },
  {
    kind: 'function',
    name: 'noop_procedure',
    path: `${APP_PATH}/function:noop_procedure`,
    hasChildren: false,
    detail: '()',
  },
];

/** A plausible ConnectionSummary for a connection created through the dialog. */
export function postgresConnectionSummary(
  id: string,
  name: string,
  color: ConnectionSummary['color'],
): ConnectionSummary {
  return sharedConnectionSummary('postgres', 5432, 'kira_test', 'postgres', id, name, color);
}

export const BIG_ROWS_PATH = `${APP_PATH}/table:big_rows`;
export const NULLS_PATH = `${APP_PATH}/table:nulls_and_unicode`;

/** Real captured describe() for app.big_rows (1,000,000 rows, id/hash). */
export const BIG_ROWS_META = {
  path: 'database:kira_test/schema:app/table:big_rows',
  kind: 'table',
  name: 'big_rows',
  qualifiedName: 'app.big_rows',
  columns: [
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
      name: 'hash',
      position: 2,
      dataType: 'text',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [],
  referencedBy: [],
  indexes: [
    {
      name: 'big_rows_pkey',
      columns: ['id'],
      unique: true,
      primary: true,
      method: 'btree',
    },
  ],
  rowEstimate: 1000000,
  comment: null,
};

export const NULLS_META = {
  path: 'database:kira_test/schema:app/table:nulls_and_unicode',
  kind: 'table',
  name: 'nulls_and_unicode',
  qualifiedName: 'app.nulls_and_unicode',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: "nextval('app.nulls_and_unicode_id_seq'::regclass)",
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'label',
      position: 2,
      dataType: 'text',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'note',
      position: 3,
      dataType: 'text',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'big_text',
      position: 4,
      dataType: 'text',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'big_blob',
      position: 5,
      dataType: 'bytea',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [],
  referencedBy: [],
  indexes: [
    {
      name: 'nulls_and_unicode_pkey',
      columns: ['id'],
      unique: true,
      primary: true,
      method: 'btree',
    },
  ],
  rowEstimate: null,
  comment: null,
};

export const BIG_ROWS_COLUMNS: ColumnDescriptor[] = [
  {
    name: 'id',
    dataType: 'integer',
    typeClass: 'number',
    nullable: false,
    isPrimaryKey: true,
    generated: false,
  },
  {
    name: 'hash',
    dataType: 'text',
    typeClass: 'text',
    nullable: false,
    isPrimaryKey: false,
    generated: false,
  },
];

const BIG_ROWS_FIRST_PAGE: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: MD5_ROWS,
  position: {
    offset: 0,
    pageSize: 100,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwMCJdLCJmIjoiNzY3Y2NlNDM1NDhmNjc5ZiJ9',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};

/** Real captured pageSize-100 read of app.nulls_and_unicode's 4 rows; the last row's big_text/big_blob are truncated by the server (truncatedCells: 2). */
export const NULLS_AND_UNICODE_PAGE: LogicalPage = {
  kind: 'tabular',
  columns: NULLS_AND_UNICODE_COLUMNS,
  rows: NULLS_AND_UNICODE_ROWS,
  position: {
    offset: 0,
    pageSize: 100,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 2,
};

/** A connectable postgres fixture opened to `app.big_rows` at the stock pageSize-100 read. */
export function bigRowsFixture(connectionId: string): {
  control: ControlSnapshot[];
  port: PortSnapshot[];
} {
  return {
    control: [
      ...connectAndExpandControl(connectionId),
      {
        channel: IPC.treeDescribe,
        args: { connectionId, path: BIG_ROWS_PATH, refresh: false, tabId: null },
        response: { meta: BIG_ROWS_META, source: 'server' },
      },
    ],
    port: [
      {
        op: DATA_OP.read,
        payload: {
          connectionId,
          path: BIG_ROWS_PATH,
          projection: null,
          filter: null,
          sort: null,
          pageSize: 100,
          cursor: { mode: 'offset', offset: 0 },
        },
        response: { kind: 'read', page: BIG_ROWS_FIRST_PAGE, source: 'server' },
      },
    ],
  };
}

export function nullsAndUnicodeFixture(connectionId: string): {
  control: ControlSnapshot[];
  port: PortSnapshot[];
} {
  return {
    control: [
      ...connectAndExpandControl(connectionId),
      {
        channel: IPC.treeDescribe,
        args: { connectionId, path: NULLS_PATH, refresh: false, tabId: null },
        response: { meta: NULLS_META, source: 'server' },
      },
    ],
    port: [
      {
        op: DATA_OP.read,
        payload: {
          connectionId,
          path: NULLS_PATH,
          projection: null,
          filter: null,
          sort: null,
          pageSize: 100,
          cursor: { mode: 'offset', offset: 0 },
        },
        response: { kind: 'read', page: NULLS_AND_UNICODE_PAGE, source: 'server' },
      },
    ],
  };
}

// Exported because budgets.spec.ts and perf.spec.ts both need the identical pageSize=10000 page.
export function bigRowsRow(id: number): [string, string] {
  return [String(id), createHash('md5').update(String(id)).digest('hex')];
}
export function bigRowsRows(count: number, startId: number): [string, string][] {
  return Array.from({ length: count }, (_, i) => bigRowsRow(startId + i));
}

/** `app.big_rows` at pageSize=10000, offset=0, the page budgets.spec.ts and perf.spec.ts scroll; `nextToken` is a real capture, a pure function of the page's content. */
export function bigRowsHugePage(connectionId: string): PortSnapshot {
  return {
    op: DATA_OP.read,
    payload: {
      connectionId,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10000,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: BIG_ROWS_COLUMNS,
        rows: bigRowsRows(10000, 1),
        position: {
          offset: 0,
          pageSize: 10000,
          hasMore: true,
          nextToken: 'eyJ2IjoxLCJrIjpbIjEwMDAwIl0sImYiOiI1YWIwNzAyNWZmMWNkZmE1In0',
          prevToken: null,
          strategy: 'keyset',
        },
        truncatedCells: 0,
      },
      source: 'server',
    },
  };
}
