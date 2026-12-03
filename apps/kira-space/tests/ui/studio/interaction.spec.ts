import type { Locator, Page } from '@playwright/test';
import type { ConnectionSummary } from '@shared/domain/connection';
import type { ObjectMeta } from '@shared/domain/tree';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { primaryChord } from './support/chord';
import { installClipboardShim } from './support/clipboard';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import {
  cellNavButton,
  cellText,
  clickCellNav,
  fkPreview,
  gridCell,
  gutterCell,
  headerCell,
  nullMarker,
} from './support/grid';
import {
  APP_PATH,
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, findRow, openRowMenu, settleFrames } from './support/tree';

// Real captures of the FK graph and app.composite_pk reads (scripts/capture-postgres-tree.ts).
// Not covered: the Operations panel (mockRuntime has no `Events.On`, so no `op-row` appears) and native-menu shortcuts (only the native menu owns them; this tier has no `ElectronApplication`).
// `navigator.clipboard.readText()` throws NotAllowedError under WebKit even with `clipboard-read` granted; `installClipboardShim` swaps in an in-memory store.
// Playwright's WebKit reports a Mac `userAgent` on every host OS and `isMac` reads it in the page, so `DUPLICATE_KEY`/`COPY_KEY`/`DELETE_KEY` derive from the page; `TOGGLE_MODIFIER` is an OS-level input quirk and keys off the host platform.

const COMPOSITE_PATH = COMPOSITE_PK_PATH;
const EMPLOYEES_PATH = `${APP_PATH}/table:employees`;
const ORDERS_PATH = `${APP_PATH}/table:orders`;
const CUSTOMERS_PATH = `${APP_PATH}/table:customers`;
const PRODUCTS_PATH = `${APP_PATH}/table:products`;

const CONNECTION_ID = 'conn-interaction';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Interaction DB', 'green');
const DUPLICATE_SUMMARY: ConnectionSummary = {
  ...CONNECTION_SUMMARY,
  id: 'conn-interaction-copy',
  name: 'Interaction DB copy',
  sortOrder: 1,
  createdAt: '2026-01-01T00:00:01.000Z',
  updatedAt: '2026-01-01T00:00:01.000Z',
};

const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const ORDER_ITEMS_FIXTURE = orderItemsFixture(CONNECTION_ID);

// Real captures (scripts/capture-postgres-tree.ts) of the FK graph's describe() output, transcribed verbatim.
const ORDERS_META: ObjectMeta = {
  path: ORDERS_PATH,
  kind: 'table',
  name: 'orders',
  qualifiedName: 'app.orders',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: "nextval('app.orders_id_seq'::regclass)",
      isPrimaryKey: true,
      comment: null,
    },
    {
      name: 'customer_id',
      position: 2,
      dataType: 'integer',
      nullable: false,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
    {
      name: 'ordered_at',
      position: 3,
      dataType: 'timestamp with time zone',
      nullable: false,
      defaultExpr: 'now()',
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [
    {
      name: 'orders_customer_id_fkey',
      columns: ['customer_id'],
      referencedPath: CUSTOMERS_PATH,
      referencedColumns: ['id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  referencedBy: [
    {
      name: 'order_items_order_id_fkey',
      columns: ['id'],
      referencedPath: ORDER_ITEMS_PATH,
      referencedColumns: ['order_id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  indexes: [{ name: 'orders_pkey', columns: ['id'], unique: true, primary: true, method: 'btree' }],
  rowEstimate: null,
  comment: null,
};

const CUSTOMERS_META: ObjectMeta = {
  path: CUSTOMERS_PATH,
  kind: 'table',
  name: 'customers',
  qualifiedName: 'app.customers',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: "nextval('app.customers_id_seq'::regclass)",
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
    {
      name: 'region_id',
      position: 3,
      dataType: 'integer',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  foreignKeys: [
    {
      name: 'customers_region_id_fkey',
      columns: ['region_id'],
      referencedPath: `${APP_PATH}/table:regions`,
      referencedColumns: ['id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  referencedBy: [
    {
      name: 'orders_customer_id_fkey',
      columns: ['id'],
      referencedPath: ORDERS_PATH,
      referencedColumns: ['customer_id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  indexes: [
    { name: 'customers_pkey', columns: ['id'], unique: true, primary: true, method: 'btree' },
  ],
  rowEstimate: null,
  comment: null,
};

const EMPLOYEES_META: ObjectMeta = {
  path: EMPLOYEES_PATH,
  kind: 'table',
  name: 'employees',
  qualifiedName: 'app.employees',
  columns: [
    {
      name: 'id',
      position: 1,
      dataType: 'integer',
      nullable: false,
      defaultExpr: "nextval('app.employees_id_seq'::regclass)",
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
    {
      name: 'manager_id',
      position: 3,
      dataType: 'integer',
      nullable: true,
      defaultExpr: null,
      isPrimaryKey: false,
      comment: null,
    },
  ],
  primaryKey: ['id'],
  // employees references itself (self-referencing FK): manager_id to id.
  foreignKeys: [
    {
      name: 'employees_manager_id_fkey',
      columns: ['manager_id'],
      referencedPath: EMPLOYEES_PATH,
      referencedColumns: ['id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  referencedBy: [
    {
      name: 'employees_manager_id_fkey',
      columns: ['id'],
      referencedPath: EMPLOYEES_PATH,
      referencedColumns: ['manager_id'],
      onDelete: 'NO ACTION',
      onUpdate: 'NO ACTION',
    },
  ],
  indexes: [
    { name: 'employees_pkey', columns: ['id'], unique: true, primary: true, method: 'btree' },
  ],
  rowEstimate: null,
  comment: null,
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Interaction DB', 'green'),
    response: CONNECTION_SUMMARY,
  },
  ...FIXTURE.control,
  ...ORDER_ITEMS_FIXTURE.control,
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: ORDERS_PATH, refresh: false, tabId: null },
    response: { meta: ORDERS_META, source: 'server' },
  },
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: CUSTOMERS_PATH, refresh: false, tabId: null },
    response: { meta: CUSTOMERS_META, source: 'server' },
  },
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: EMPLOYEES_PATH, refresh: false, tabId: null },
    response: { meta: EMPLOYEES_META, source: 'server' },
  },
  // Tree shortcuts: F2 rename opens the edit dialog, Ctrl/Cmd+D duplicates; no connectionsReveal snapshot because the dialog does not fetch the secret.
  { channel: IPC.connectionsDuplicate, args: { id: CONNECTION_ID }, response: DUPLICATE_SUMMARY },
];

function readPayload(
  path: string,
  extra?: Partial<Record<'filter' | 'sort' | 'projection', unknown>>,
) {
  return {
    connectionId: CONNECTION_ID,
    path,
    projection: extra?.projection ?? null,
    filter: extra?.filter ?? null,
    sort: extra?.sort ?? null,
    pageSize: 100,
    cursor: { mode: 'offset' as const, offset: 0 },
  };
}

// The FK preview popover's tab-free fetch: always pageSize 10 (fkPreview.ts), so a distinct mock entry from the pageSize-100 read.
function previewPayload(path: string, filter: string) {
  return {
    connectionId: CONNECTION_ID,
    path,
    projection: null,
    filter,
    sort: null,
    pageSize: 10,
    cursor: { mode: 'offset' as const, offset: 0 },
  };
}

const PORT: PortSnapshot[] = [
  ...FIXTURE.port,
  ...ORDER_ITEMS_FIXTURE.port,
  {
    op: DATA_OP.read,
    payload: readPayload(COMPOSITE_PATH, { filter: `"name" = 'tenant 1 / entity 1'` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: [['1', '1', 'tenant 1 / entity 1']],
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
  {
    op: DATA_OP.read,
    payload: readPayload(COMPOSITE_PATH, { filter: `"name" IS NULL` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: [],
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
  {
    op: DATA_OP.read,
    payload: readPayload(COMPOSITE_PATH, {
      sort: { kind: 'structured', terms: [{ column: 'entity_id', direction: 'asc' }] },
    }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: [
          ['1', '1', 'tenant 1 / entity 1'],
          ['2', '1', 'tenant 2 / entity 1'],
          ['1', '2', 'tenant 1 / entity 2'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(COMPOSITE_PATH, {
      sort: { kind: 'structured', terms: [{ column: 'entity_id', direction: 'desc' }] },
    }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: [
          ['1', '2', 'tenant 1 / entity 2'],
          ['2', '1', 'tenant 2 / entity 1'],
          ['1', '1', 'tenant 1 / entity 1'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(COMPOSITE_PATH, { projection: ['tenant_id', 'name'] }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          COMPOSITE_PK_COLUMNS[0] as (typeof COMPOSITE_PK_COLUMNS)[number],
          COMPOSITE_PK_COLUMNS[2] as (typeof COMPOSITE_PK_COLUMNS)[number],
        ],
        rows: [
          ['1', 'tenant 1 / entity 1'],
          ['1', 'tenant 1 / entity 2'],
          ['2', 'tenant 2 / entity 1'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(ORDERS_PATH),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: true,
            generated: false,
          },
          {
            name: 'customer_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'ordered_at',
            dataType: 'timestamp with time zone',
            typeClass: 'temporal',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [
          ['1', '1', '2026-08-30 18:04:36.22154+00'],
          ['2', '2', '2026-08-30 18:04:36.22154+00'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(ORDERS_PATH, { filter: `customer_id = 1` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: true,
            generated: false,
          },
          {
            name: 'customer_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'ordered_at',
            dataType: 'timestamp with time zone',
            typeClass: 'temporal',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', '1', '2026-08-30 18:04:36.22154+00']],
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
  {
    op: DATA_OP.read,
    payload: readPayload(ORDERS_PATH, { filter: `id = 1` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: true,
            generated: false,
          },
          {
            name: 'customer_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'ordered_at',
            dataType: 'timestamp with time zone',
            typeClass: 'temporal',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', '1', '2026-08-30 18:04:36.22154+00']],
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
  {
    op: DATA_OP.read,
    payload: readPayload(CUSTOMERS_PATH, { filter: `id = 1` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'region_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: true,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', 'Acme Co', '1']],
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
  {
    op: DATA_OP.read,
    payload: readPayload(EMPLOYEES_PATH),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'manager_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: true,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [
          ['1', 'Ada', null],
          ['2', 'Grace', '1'],
          ['3', 'Alan', '1'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(EMPLOYEES_PATH, { filter: `manager_id = 1` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'manager_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: true,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [
          ['2', 'Grace', '1'],
          ['3', 'Alan', '1'],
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
  {
    op: DATA_OP.read,
    payload: readPayload(PRODUCTS_PATH, { filter: `id = 1` }),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'price',
            dataType: 'numeric(10,2)',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', 'Widget', '9.99']],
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
  {
    op: DATA_OP.read,
    payload: previewPayload(CUSTOMERS_PATH, `id = 1`),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'region_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: true,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', 'Acme Co', '1']],
        position: {
          offset: 0,
          pageSize: 10,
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
  {
    op: DATA_OP.read,
    payload: previewPayload(PRODUCTS_PATH, `id = 1`),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'price',
            dataType: 'numeric(10,2)',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', 'Widget', '9.99']],
        position: {
          offset: 0,
          pageSize: 10,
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
  {
    op: DATA_OP.read,
    payload: previewPayload(ORDERS_PATH, `id = 1`),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: true,
            generated: false,
          },
          {
            name: 'customer_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'ordered_at',
            dataType: 'timestamp with time zone',
            typeClass: 'temporal',
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [['1', '1', '2026-08-30 18:04:36.22154+00']],
        position: {
          offset: 0,
          pageSize: 10,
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
  // Case 4: a "no matching row" preview; Orders row 1's customer_id (2) comes back empty (an orphaned FK value, or the row was deleted).
  {
    op: DATA_OP.read,
    payload: previewPayload(CUSTOMERS_PATH, `id = 2`),
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: [
          {
            name: 'id',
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
            nullable: false,
            isPrimaryKey: false,
            generated: false,
          },
          {
            name: 'region_id',
            dataType: 'integer',
            typeClass: 'number',
            nullable: true,
            isPrimaryKey: false,
            generated: false,
          },
        ],
        rows: [],
        position: {
          offset: 0,
          pageSize: 10,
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
];

async function menuItemIds(page: Page): Promise<string[]> {
  const menu = page.locator('[data-testid="context-menu"]');
  return menu
    .locator(
      '[data-testid^="menu-item-"]:not([data-testid$="-shortcut"]), [data-slot="dropdown-menu-separator"]',
    )
    .evaluateAll((els) =>
      els.map((el) =>
        el.getAttribute('data-slot') === 'dropdown-menu-separator'
          ? '--separator--'
          : (el.getAttribute('data-testid') ?? '').replace('menu-item-', ''),
      ),
    );
}

// v6 anchors a drag at the cell under the first pointer move, not the mousedown; Playwright teleports the pointer, so nudge inside the start cell first.
async function nudgeInside(page: Page, locator: Locator): Promise<void> {
  const box = await locator.boundingBox();
  if (!box) throw new Error('drag start cell has no box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 + 4);
}

async function rightClick(locator: Locator): Promise<void> {
  const page = locator.page();
  const menu = page.locator('[data-testid="context-menu"]');
  for (let attempt = 0; attempt < 4; attempt++) {
    // SlickGrid can re-render the target row between the scroll and the click under load; a detached element throws instead of retrying, so count it as a failed attempt.
    try {
      await locator.scrollIntoViewIfNeeded();
      await settleFrames(page);
      await locator.click({ button: 'right' });
      await expect(menu).toBeVisible();
      await settleFrames(page);
      if (await menu.isVisible()) return;
    } catch (error) {
      if (attempt === 3) throw error;
    }
  }
  await expect(menu).toBeVisible();
}

async function openSubmenu(page: Page, triggerId: string): Promise<void> {
  await page.locator(`[data-testid="menu-item-${triggerId}"]`).hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
}

async function clipboardText(page: Page): Promise<string> {
  return page.evaluate(() => navigator.clipboard.readText());
}

async function discardChanges(page: Page): Promise<void> {
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
}

test('interaction completeness — grid menus, selection, copy/paste, shortcuts', async ({
  relaunch,
}) => {
  test.setTimeout(240_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await installClipboardShim(page);

  // Playwright's WebKit always reports a Mac userAgent (see header): derive the chords from the page's `isMac`, not `process.platform`.
  const isMac = await page.evaluate(() => navigator.userAgent.includes('Mac'));
  const DUPLICATE_KEY = isMac ? 'Meta+d' : 'Control+d';
  const COPY_KEY = isMac ? 'Meta+c' : 'Control+c';
  const DELETE_KEY = isMac ? 'Meta+Backspace' : 'Delete';

  await page.click('[data-testid="toggle-operations-panel"]');
  await expect(page.locator('[data-testid="operations-panel"]')).toBeVisible();

  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  await connectAndExpand(page, 'Interaction DB', 'green');

  const compositeRow = await findRow(page, COMPOSITE_PATH);
  await compositeRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'name')).toBeVisible();

  const row0Name = await cellText(page, 0, 'name');
  expect(row0Name).toBe('tenant 1 / entity 1');

  await rightClick(gridCell(page, 0, 'name'));
  expect(await menuItemIds(page)).toEqual([
    'copy',
    'copy-with-header',
    'copy-as-json',
    'paste',
    '--separator--',
    'edit',
    'set-null',
    'delete-row',
    'filter-by-value',
  ]);

  await expect(page.locator('[data-testid="menu-item-copy-shortcut"]')).toHaveText(
    /^(⌘C|Ctrl\+C)$/,
  );
  await expect(page.locator('[data-testid="menu-item-edit-shortcut"]')).toHaveText(/^(⏎|Enter)$/);

  await page.click('[data-testid="menu-item-copy"]');
  expect(await clipboardText(page)).toBe(row0Name);

  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-copy-with-header"]');
  expect(await clipboardText(page)).toBe(`name\n${row0Name}`);

  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-copy-as-json"]');
  expect(await clipboardText(page)).toBe(JSON.stringify(row0Name));

  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-edit"]');
  const cellInput = page.locator('[data-testid="grid-cell-input"]');
  await expect(cellInput).toBeVisible();
  await expect(cellInput).toHaveValue(row0Name);
  await cellInput.press('Escape');
  await expect(cellInput).toHaveCount(0);

  // Filter by this value takes the "= value" branch, quoted with Postgres double quotes.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-filter-by-value"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'name')).toBe(row0Name);

  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });

  // Set NULL stages an actual SQL NULL, never a string; the inline input cannot express it.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-set-null"]');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await expect(nullMarker(gridCell(page, 0, 'name'))).toHaveText('NULL');

  // No fixture row has a NULL name, so 0 matching rows proves the clause is IS NULL, not = ''.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-filter-by-value"]');
  await expect(page.locator('.no-rows')).toBeVisible({ timeout: 10_000 });

  // Staged changes are keyed by primary key: the filter reload keeps the staged NULL. Revert it to restore the real value.
  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await rightClick(gutterCell(page, 0));
  await page.click('[data-testid="menu-item-revert-row"]');
  await expect(gridCell(page, 0, 'name')).not.toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe(row0Name);

  // Row selection convention: right-clicking inside the selection acts on all of it; right-clicking outside replaces the selection with that row first.
  await gutterCell(page, 0).click();
  await gutterCell(page, 2).click({ modifiers: ['Shift'] });
  await rightClick(gutterCell(page, 1));
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-tsv"]');
  const allRowsTsv = await clipboardText(page);
  expect(allRowsTsv.split('\n')).toHaveLength(3);
  expect(allRowsTsv).toContain('tenant 1 / entity 1');
  expect(allRowsTsv).toContain('tenant 1 / entity 2');
  expect(allRowsTsv).toContain('tenant 2 / entity 1');

  await gutterCell(page, 0).click();
  await rightClick(gutterCell(page, 2));
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-csv"]');
  const row2Csv = await clipboardText(page);
  expect(row2Csv.trim()).toBe('2,1,tenant 2 / entity 1');

  await gutterCell(page, 0).click();
  await gutterCell(page, 2).click({ modifiers: ['Control'] });
  await rightClick(gutterCell(page, 0));
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-json"]');
  const disjointJson = JSON.parse(await clipboardText(page)) as Array<Record<string, unknown>>;
  expect(disjointJson).toHaveLength(2);
  expect(disjointJson.map((r) => r.name).sort()).toEqual(
    ['tenant 1 / entity 1', 'tenant 2 / entity 1'].sort(),
  );

  // The gutter handlers read the row off `data-row`; a wrong attribute name fails silently (no range forms), so this covers the binding beyond click selection.
  await gutterCell(page, 0).hover();
  await page.mouse.down();
  await nudgeInside(page, gutterCell(page, 0));
  await gutterCell(page, 1).hover();
  await gutterCell(page, 2).hover();
  await page.mouse.up();
  await rightClick(gutterCell(page, 1));
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-tsv"]');
  const draggedRowsTsv = await clipboardText(page);
  expect(draggedRowsTsv.split('\n')).toHaveLength(3);
  expect(draggedRowsTsv).toContain('tenant 1 / entity 1');
  expect(draggedRowsTsv).toContain('tenant 1 / entity 2');
  expect(draggedRowsTsv).toContain('tenant 2 / entity 1');

  // Same drag over grid cells (dragToSelect): a same-column, multi-row drag keeps the `kira-cell-selected` count one cell per row.
  await gridCell(page, 0, 'name').hover();
  await page.mouse.down();
  await nudgeInside(page, gridCell(page, 0, 'name'));
  await gridCell(page, 1, 'name').hover();
  await gridCell(page, 2, 'name').hover();
  await page.mouse.up();
  await expect(page.locator('[data-testid="grid-cell"].kira-cell-selected')).toHaveCount(3);
  await expect(gridCell(page, 0, 'name')).toHaveClass(/kira-cell-selected/);
  await expect(gridCell(page, 1, 'name')).toHaveClass(/kira-cell-selected/);
  await expect(gridCell(page, 2, 'name')).toHaveClass(/kira-cell-selected/);

  await gutterCell(page, 0).click();
  await rightClick(gutterCell(page, 0));
  await page.click('[data-testid="menu-item-duplicate-row"]');
  const insertRow = page.locator('[data-testid="grid-row-insert"]');
  await expect(insertRow).toHaveCount(1);
  const insertInputs = insertRow.locator('[data-testid="grid-cell-insert"] input');
  await expect(insertInputs.nth(0)).toHaveValue(''); // tenant_id (PK) left blank
  await expect(insertInputs.nth(1)).toHaveValue(''); // entity_id (PK) left blank
  await expect(insertInputs.nth(2)).toHaveValue('tenant 1 / entity 1'); // name copied
  await discardChanges(page);
  await expect(insertRow).toHaveCount(0);

  await gutterCell(page, 1).click();
  await rightClick(gutterCell(page, 1));
  await page.click('[data-testid="menu-item-delete-row"]');
  await expect(page.locator('[data-testid="grid-row"][data-row="1"]')).toHaveClass(
    /pending-delete/,
  );
  await discardChanges(page);

  const row0OriginalName = await cellText(page, 0, 'name');
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('reverted via row menu');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await rightClick(gutterCell(page, 0));
  await page.click('[data-testid="menu-item-revert-row"]');
  await expect(gridCell(page, 0, 'name')).not.toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe(row0OriginalName);

  await rightClick(headerCell(page, 'entity_id'));
  expect(await menuItemIds(page)).toEqual([
    'sort-asc',
    'sort-desc',
    'clear-sort',
    '--separator--',
    'hide-column',
    'show-all-columns',
    '--separator--',
    'copy-column-name',
    'copy-column-values',
    '--separator--',
    'mark-pii',
  ]);
  await page.click('[data-testid="menu-item-sort-asc"]');
  await expect(headerCell(page, 'entity_id')).toHaveAttribute('data-sort', 'asc');

  await rightClick(headerCell(page, 'entity_id'));
  await page.click('[data-testid="menu-item-sort-desc"]');
  await expect(headerCell(page, 'entity_id')).toHaveAttribute('data-sort', 'desc');

  await rightClick(headerCell(page, 'entity_id'));
  await page.click('[data-testid="menu-item-clear-sort"]');
  // `.slick-sort-indicator` exists on every sortable header; its modifier classes, not its presence, say whether a column is sorted.
  await expect(page.locator('.slick-sort-indicator-asc, .slick-sort-indicator-desc')).toHaveCount(
    0,
  );

  await rightClick(headerCell(page, 'name'));
  await page.click('[data-testid="menu-item-copy-column-name"]');
  expect(await clipboardText(page)).toBe('name');

  await rightClick(headerCell(page, 'name'));
  await page.click('[data-testid="menu-item-copy-column-values"]');
  const columnValues = (await clipboardText(page)).split('\n');
  expect(columnValues).toEqual(
    expect.arrayContaining(['tenant 1 / entity 1', 'tenant 1 / entity 2', 'tenant 2 / entity 1']),
  );

  await rightClick(headerCell(page, 'entity_id'));
  await page.click('[data-testid="menu-item-hide-column"]');
  await expect(headerCell(page, 'entity_id')).toHaveCount(0);

  await rightClick(headerCell(page, 'tenant_id'));
  await page.click('[data-testid="menu-item-show-all-columns"]');
  await expect(headerCell(page, 'entity_id')).toBeVisible();

  // Local grid copy/paste via Ctrl+C/Ctrl+V binds the platform primary modifier (grid.paste); rows beyond the loaded page become pending inserts.
  await page.evaluate(() => navigator.clipboard.writeText('typed via paste'));
  await gridCell(page, 0, 'name').click();
  await grid.focus();
  await page.keyboard.press(await primaryChord(page, 'v'));
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('typed via paste');
  await discardChanges(page);

  await page.evaluate(() =>
    navigator.clipboard.writeText('2\t1\tedited last row\n3\t3\tbrand new row'),
  );
  await gridCell(page, 2, 'tenant_id').click();
  await grid.focus();
  await page.keyboard.press(await primaryChord(page, 'v'));
  await expect(gridCell(page, 2, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 2, 'name')).toBe('edited last row');
  const pastedInsertRow = page.locator('[data-testid="grid-row-insert"]');
  await expect(pastedInsertRow).toHaveCount(1);
  const pastedInsertInputs = pastedInsertRow.locator('[data-testid="grid-cell-insert"] input');
  await expect(pastedInsertInputs.nth(0)).toHaveValue('3');
  await expect(pastedInsertInputs.nth(1)).toHaveValue('3');
  await expect(pastedInsertInputs.nth(2)).toHaveValue('brand new row');

  // Regression: pasting again onto the same staged insert row (a 'row'-kind selection) updates it instead of appending a second one.
  const pastedRow = Number(await pastedInsertRow.getAttribute('data-row'));
  await page.evaluate(() => navigator.clipboard.writeText('3\t3\tupdated brand new row'));
  await gutterCell(page, pastedRow).click();
  await grid.focus();
  await page.keyboard.press(await primaryChord(page, 'v'));
  await expect(pastedInsertRow).toHaveCount(1);
  await expect(pastedInsertInputs.nth(0)).toHaveValue('3');
  await expect(pastedInsertInputs.nth(1)).toHaveValue('3');
  await expect(pastedInsertInputs.nth(2)).toHaveValue('updated brand new row');
  await discardChanges(page);

  await page.evaluate(() => navigator.clipboard.writeText('typed via paste menu'));
  await rightClick(gridCell(page, 0, 'name'));
  await expect(page.locator('[data-testid="menu-item-paste-shortcut"]')).toHaveText(
    /^(⌘V|Ctrl\+V)$/,
  );
  await page.click('[data-testid="menu-item-paste"]');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('typed via paste menu');
  await discardChanges(page);

  // Ctrl/Cmd+V inside the open cell editor is the browser's paste, not the grid's spread-down paste: a multi-line clipboard must not stage rows below.
  const editorBefore = await cellText(page, 1, 'name');
  await page.evaluate(() => navigator.clipboard.writeText('line one\nline two'));
  await gridCell(page, 0, 'name').dblclick();
  const editorInput = page.locator('[data-testid="grid-cell-input"]');
  await expect(editorInput).toBeVisible();
  await page.keyboard.press('ControlOrMeta+V');
  await expect(editorInput).toBeVisible();
  expect(await cellText(page, 1, 'name')).toBe(editorBefore);
  await expect(gridCell(page, 1, 'name')).not.toHaveClass(/pending-edit/);
  await editorInput.fill('a\nb');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await gridCell(page, 0, 'name').dblclick();
  await expect(editorInput).toHaveValue('a\nb');
  await page.keyboard.press('Escape');
  await discardChanges(page);

  // The row menu's Duplicate/Delete shortcuts dispatch through the same rowMenu() builder as a right-click, so a keypress yields the same pending-change state.
  await rightClick(gutterCell(page, 1));
  await expect(page.locator('[data-testid="menu-item-delete-row-shortcut"]')).toHaveText(
    /^(Delete|⌘⌫)$/,
  );
  await expect(page.locator('[data-testid="menu-item-duplicate-row-shortcut"]')).toHaveText(
    /^(Ctrl\+D|⌘D)$/,
  );
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  await gutterCell(page, 1).click();
  await grid.focus();
  await page.keyboard.press(DELETE_KEY);
  await expect(page.locator('[data-testid="grid-row"][data-row="1"]')).toHaveClass(
    /pending-delete/,
  );
  await discardChanges(page);

  await gutterCell(page, 0).click();
  await grid.focus();
  await page.keyboard.press(DUPLICATE_KEY);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(1);
  await discardChanges(page);

  // A tab-scoped shortcut prints on the tab menu though the key acts on the active tab, not the right-clicked one.
  await page.locator('[data-testid="tab"]').first().click({ button: 'right' });
  await expect(page.locator('[data-testid="menu-item-close-shortcut"]')).toHaveText(
    /^(⌘W|Ctrl\+W)$/,
  );
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  await openRowMenu(page, '');
  await expect(page.locator('[data-testid="menu-item-refresh-shortcut"]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  const connRow = connectionRow(page, 'Interaction DB');
  await expect(connRow).toHaveCount(1);
  await connRow.click();
  // `aria-selected` is the stable selected-state check: `cn()` folds selected into `bg-select` via a computed.
  await expect(connRow).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press(COPY_KEY);
  expect(await clipboardText(page)).toBe('Interaction DB');

  // Rename lives in the connection's file: F2 opens nothing.
  await connRow.click();
  await page.keyboard.press('F2');
  await expect(page.locator('[data-testid="connection-file-dialog"]')).toHaveCount(0);

  // Ctrl/Cmd+D last: the duplicate connection row would make `connectionRow`'s filter ambiguous afterwards.
  const connectionCountBefore = await page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .count();
  await connRow.click();
  await page.keyboard.press(DUPLICATE_KEY);
  await expect(page.locator('[data-testid="tree-row"][data-kind="connection"]')).toHaveCount(
    connectionCountBefore + 1,
  );

  // An outbound FK-cell click opens a read-only preview popover anchored at the click; "Open in new tab" inside it is the jump.
  const ordersRow = await findRow(page, ORDERS_PATH);
  await ordersRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'customer_id')).toBeVisible();
  expect(await cellText(page, 0, 'customer_id')).toBe('1');

  let tabCount = await page.locator('[data-testid="tab"]').count();
  await clickCellNav(page, 0, 'customer_id');
  await expect(fkPreview(page)).toBeVisible();
  await expect(fkPreview(page)).toContainText('customers');
  await expect(fkPreview(page)).toContainText('Acme Co');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount);

  await fkPreview(page).locator('[data-testid="fk-preview-open"]').click();
  await expect(fkPreview(page)).toHaveCount(0);
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'name')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'name')).toBe('Acme Co');

  // The button lives in a cell only once hovered or selected, so select the cell first.
  await gridCell(page, 0, 'id').click();
  await expect(cellNavButton(page, 0, 'id')).toHaveAttribute('data-nav-kind', 'pk');
  tabCount = await page.locator('[data-testid="tab"]').count();
  await cellNavButton(page, 0, 'id').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'customer_id')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'customer_id')).toBe('1');

  const employeesRow = await findRow(page, EMPLOYEES_PATH);
  await employeesRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'manager_id')).toBeVisible();
  expect(await cellText(page, 0, 'name')).toBe('Ada');
  await expect(nullMarker(gridCell(page, 0, 'manager_id'))).toHaveText('NULL');
  await gridCell(page, 0, 'manager_id').click();
  await expect(cellNavButton(page, 0, 'manager_id')).toHaveCount(0);
  await expect(fkPreview(page)).toHaveCount(0);

  tabCount = await page.locator('[data-testid="tab"]').count();
  await clickCellNav(page, 0, 'id');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(2, { timeout: 10_000 });
  const reportNames = [await cellText(page, 0, 'name'), await cellText(page, 1, 'name')].sort();
  expect(reportNames).toEqual(['Alan', 'Grace']);

  // Row 0 has a nav button on its manager_id cell, and the cell menu offers the same navigation as one shared function, so they cannot disagree.
  await rightClick(gridCell(page, 0, 'manager_id'));
  const fkMenuIds = await menuItemIds(page);
  expect(fkMenuIds.some((id) => id.startsWith('go-to-referenced-'))).toBe(true);
  expect(fkMenuIds.some((id) => id.startsWith('edit-referenced-'))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  // A row with two outbound FKs (order_items.order_id and product_id) gets two independent nav buttons, each targeting its own table.
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'order_id')).toBeVisible();
  await expect(headerCell(page, 'product_id')).toBeVisible();
  expect(await cellText(page, 0, 'order_id')).toBe('1');
  expect(await cellText(page, 0, 'product_id')).toBe('1');

  tabCount = await page.locator('[data-testid="tab"]').count();
  await rightClick(gridCell(page, 0, 'product_id'));
  const editMenuIds = await menuItemIds(page);
  const editItemId = editMenuIds.find((id) => id.startsWith('edit-referenced-'));
  expect(editItemId).toBeDefined();
  await page.click(`[data-testid="menu-item-${editItemId}"]`);
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'price')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'name')).toBe('Widget');

  const cellEditorPanel = page.locator('[data-testid="cell-editor-panel"]');
  await expect(cellEditorPanel).toBeVisible();
  await expect(cellEditorPanel).toHaveAttribute('data-cell-key', /:0:name$/);

  // Real host key handling, not the page's `navigator.userAgent` (WebKit reports 'Macintosh'): Monaco select-all is the browser's native binding. Mirrors cell-editor.spec.ts.
  const SELECT_ALL = process.platform === 'darwin' ? 'Meta+A' : 'Control+A';
  await cellEditorPanel.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"Deluxe Widget"');
  await page.keyboard.press(await primaryChord(page, 'Enter'));
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('"Deluxe Widget"');

  const orderItemsRowAgain = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRowAgain.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'order_id')).toBeVisible();
  tabCount = await page.locator('[data-testid="tab"]').count();
  await clickCellNav(page, 0, 'order_id');
  await expect(fkPreview(page)).toBeVisible();
  await fkPreview(page).locator('[data-testid="fk-preview-open"]').click();
  await expect(fkPreview(page)).toHaveCount(0);
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'ordered_at')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'customer_id')).toBe('1');

  // No matching row: Orders row 1's customer_id (2) comes back empty from customers (orphaned FK or deleted row); "Open in new tab" stays offered.
  const ordersRowAgain = await findRow(page, ORDERS_PATH);
  await ordersRowAgain.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'customer_id')).toBeVisible();
  expect(await cellText(page, 1, 'customer_id')).toBe('2');

  await clickCellNav(page, 1, 'customer_id');
  await expect(fkPreview(page)).toBeVisible();
  await expect(fkPreview(page).locator('[data-testid="fk-preview-empty"]')).toBeVisible();
  await expect(fkPreview(page).locator('[data-testid="fk-preview-open"]')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(fkPreview(page)).toHaveCount(0);
});
