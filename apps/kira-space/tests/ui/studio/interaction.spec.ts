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

// Real captures of the regions -> customers -> orders -> order_items <- products FK graph and app.composite_pk's filter,
// sort and projection reads (scripts/capture-postgres-tree.ts). Three things are not covered:
//
// 1. No "Operations panel" scenario. `state/ops.ts`'s `hydrateOps()` fetches `opsRecent()` once at boot and then relies on
//    the live `control.onOpUpdate` push (a Wails `Events.On` subscription). `tests/ui/support/mockRuntime.ts` intercepts
//    only the `Call` RPC endpoint and has no `Events.On`, so an `op-row` for a statement run during the test never
//    appears. The op menu actions (reveal-tab/copy-command/copy-error/re-run/cancel) have no coverage surface.
// 2. No native-menu keyboard shortcut scenario (Command Palette, Window next/previous/close tab, View find/refresh/run
//    statement/run all). These accelerators are owned only by the native menu (`shared/domain/shortcuts.ts`), never a
//    local keydown handler: each of `onCommandPalette`/`onTabNext`/`onTabPrev`/`onTabClose`/`onViewFind`/`onViewRefresh`/
//    `onViewRun`/`onViewRunAll` in `App.vue` is wired to a `control.onXxx` push listener with no `matchesShortcut`/
//    `shortcutFor` call site. There is no `ElectronApplication` in this tier, and no keyboard path or button underneath
//    (the Command Palette has no other entry). Same root cause as (1): any `global: true` shortcut or live
//    `control.onXxx` push is out of reach here. Run Statement/Run All and grid refresh stay covered by `console.spec.ts`
//    and the toolbar-button paths below.
// 3. No `window.kira` helpers: `createConnection()` is a dialog-driven creation (`connectAndExpand`, as in
//    `console.spec.ts`); `getOps()` has nothing to port onto given (1).
//
// `navigator.clipboard.readText()` throws `NotAllowedError` under Playwright's WebKit even with `clipboard-read` granted
// (an ungestured read). `installClipboardShim` replaces `navigator.clipboard` with an in-memory store via
// `page.addInitScript` plus one reload; `copyText()` and the grid's `onPaste()` call the same interface either way.
//
// Playwright's bundled WebKit reports `navigator.userAgent` as `Macintosh` on every host OS (verified:
// `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 ...`). `renderer/shortcuts/keys.ts`'s `isMac` reads
// it inside the page, so a `process.platform === 'darwin'` check in the test picks the wrong branch: `grid.deleteRows`'s
// mac-only override (`Cmd+Backspace`) made a plain 'Delete' press match nothing. `DUPLICATE_KEY`/`COPY_KEY`/`DELETE_KEY`
// therefore derive from the page's `navigator.userAgent` after `relaunch()`. `TOGGLE_MODIFIER` (Control vs. Meta for a
// gutter toggle-click) is an OS-level input quirk on macOS hardware, not a UA read, so it keys off the host platform.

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

// // Real captures (scripts/capture-postgres-tree.ts) of the FK graph's describe() output (shape rationale:
// // packages/db-fixtures/fixtures/0001_seed.sql). Transcribed verbatim from the capture tool, not hand-written.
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
  //   // employees is its own referencedBy target (self-referencing FK): manager_id -> id.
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
  //   // Tree shortcuts: F2 rename opens the edit dialog, Ctrl/Cmd+D duplicates. No connectionsReveal snapshot: the dialog
  //   // does not fetch the secret.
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

// // The FK preview popover's tab-free fetch: same shape as readPayload() but always pageSize 10 (fkPreview.ts's
// // fetchReferencedRow), so a distinct mock entry from the pageSize-100 read that "Open in new tab" or a tab open uses.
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
  //   // --- "Filter by this value": "= value" and "IS NULL" branches, real Postgres captures ---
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
  //   // --- header menu's Sort asc/desc: real server-side ORDER BY, real row order ------------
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
  //   // --- header menu's Hide column: a narrowed projection round trip -------------------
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
  //   // --- PK/FK cell nav: orders <-> customers, employees self-FK, order_items ------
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
  //   // --- FK preview popover's pageSize-10 fetch: a distinct mock entry from the pageSize-100 reads above, one per case ---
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
  //   // Case 4: a "no matching row" preview. Orders row 1's customer_id (2) filtered against customers comes back empty (an
  //   // orphaned FK value, or the row deleted since the page loaded).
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

// // v6 anchors a drag at the cell under the first pointer move, not the mousedown. Playwright teleports the pointer, so nudge
// // inside the start cell first.
async function nudgeInside(page: Page, locator: Locator): Promise<void> {
  const box = await locator.boundingBox();
  if (!box) throw new Error('drag start cell has no box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 + 4);
}

// // Mirrors tests/ui/support/tree.ts's openRowMenu: Playwright's actionability check can scroll-into-view, and the async
// // 'scroll' event lands after the click opened a fresh menu, closing it. Drain pending scroll first. For grid cell/row/header
// // targets, not tree rows.
async function rightClick(locator: Locator): Promise<void> {
  const page = locator.page();
  const menu = page.locator('[data-testid="context-menu"]');
  for (let attempt = 0; attempt < 4; attempt++) {
    //     // SlickGrid can re-render the target row between the scroll and the click under load; a detached element throws
    //     // instead of retrying, so count it as a failed attempt.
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

  //   // Playwright's WebKit always reports a Mac userAgent (see header): derive the chords from the page's `isMac`, not
  //   // `process.platform`.
  const isMac = await page.evaluate(() => navigator.userAgent.includes('Mac'));
  const DUPLICATE_KEY = isMac ? 'Meta+d' : 'Control+d';
  const COPY_KEY = isMac ? 'Meta+c' : 'Control+c';
  const DELETE_KEY = isMac ? 'Meta+Backspace' : 'Delete';

  await page.click('[data-testid="toggle-operations-panel"]');
  await expect(page.locator('[data-testid="operations-panel"]')).toBeVisible();

  //   // The cell editor panel shows only once a cell is selected; with no grid open it starts hidden.
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  await connectAndExpand(page, 'Interaction DB', 'green');

  const compositeRow = await findRow(page, COMPOSITE_PATH);
  await compositeRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'name')).toBeVisible();

  //   // Cell context menu: Copy / Copy with header / Copy as JSON / Edit / Set NULL / Filter by this value.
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

  //   // Shortcut hints: the grid's Cmd/Ctrl+C/Enter print their key next to the menu label.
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

  //   // Filter by this value replaces the WHERE box's effect: the "= value" branch, quoted with Postgres double quotes.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-filter-by-value"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'name')).toBe(row0Name);

  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });

  // Set NULL stages an actual SQL NULL, never a string — the inline <input> can't express this.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-set-null"]');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await expect(nullMarker(gridCell(page, 0, 'name'))).toHaveText('NULL');

  //   // Filter on the null cell exercises the "IS NULL" branch: no fixture row has a NULL name, so 0 matching rows proves
  //   // the clause is IS NULL, not = ''.
  await rightClick(gridCell(page, 0, 'name'));
  await page.click('[data-testid="menu-item-filter-by-value"]');
  await expect(page.locator('.no-rows')).toBeVisible({ timeout: 10_000 });

  //   // Staged changes are keyed by primary key: the filter reload kept the staged NULL, and clearing the filter shows it
  //   // again. Revert it to restore the real value.
  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await rightClick(gutterCell(page, 0));
  await page.click('[data-testid="menu-item-revert-row"]');
  await expect(gridCell(page, 0, 'name')).not.toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe(row0Name);

  //   // Row selection accumulation (Shift range, Ctrl toggle) and the row menu's selection convention: right-clicking inside
  //   // the selection acts on all of it; right-clicking outside replaces the selection with that row first.
  await gutterCell(page, 0).click();
  await gutterCell(page, 2).click({ modifiers: ['Shift'] }); // rows [0,1,2]
  await rightClick(gutterCell(page, 1)); // inside the selection -> acts on all 3
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-tsv"]');
  const allRowsTsv = await clipboardText(page);
  expect(allRowsTsv.split('\n')).toHaveLength(3);
  expect(allRowsTsv).toContain('tenant 1 / entity 1');
  expect(allRowsTsv).toContain('tenant 1 / entity 2');
  expect(allRowsTsv).toContain('tenant 2 / entity 1');

  await gutterCell(page, 0).click(); // plain click -> replaces with [0]
  await rightClick(gutterCell(page, 2)); // outside [0] -> replaces with [2] alone
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-csv"]');
  const row2Csv = await clipboardText(page);
  expect(row2Csv.trim()).toBe('2,1,tenant 2 / entity 1');

  await gutterCell(page, 0).click(); // [0]
  //   // Control+click (Meta on macOS): on macOS a literal Control+click becomes a contextmenu event at the OS level, but the
  //   // gutter toggle-select needs a real click (TOGGLE_MODIFIER exists for that). This sandbox runs Linux/webkit, where
  //   // Control+click is a real click, so 'Control' is used unconditionally.
  await gutterCell(page, 2).click({ modifiers: ['Control'] }); // toggles row 2 in -> [0,2] disjoint
  await rightClick(gutterCell(page, 0)); // inside [0,2] -> acts on both
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-json"]');
  const disjointJson = JSON.parse(await clipboardText(page)) as Array<Record<string, unknown>>;
  expect(disjointJson).toHaveLength(2);
  expect(disjointJson.map((r) => r.name).sort()).toEqual(
    ['tenant 1 / entity 1', 'tenant 2 / entity 1'].sort(),
  );

  //   // The same [0,1,2] row range, built by a real mousedown -> mouseenter -> mouseup drag across the gutter. The gutter
  //   // handlers read the row off the row's `data-row` attribute; a wrong attribute name fails silently (no range forms), so
  //   // this covers that binding beyond click-based selection.
  await gutterCell(page, 0).hover();
  await page.mouse.down();
  await nudgeInside(page, gutterCell(page, 0));
  await gutterCell(page, 1).hover();
  await gutterCell(page, 2).hover();
  await page.mouse.up();
  await rightClick(gutterCell(page, 1)); // inside the dragged-out [0,1,2] range -> acts on all 3
  await openSubmenu(page, 'copy-rows');
  await page.click('[data-testid="menu-item-copy-rows-tsv"]');
  const draggedRowsTsv = await clipboardText(page);
  expect(draggedRowsTsv.split('\n')).toHaveLength(3);
  expect(draggedRowsTsv).toContain('tenant 1 / entity 1');
  expect(draggedRowsTsv).toContain('tenant 1 / entity 2');
  expect(draggedRowsTsv).toContain('tenant 2 / entity 1');

  //   // Same drag over grid cells (SlickHybridSelectionModel's dragToSelect): a same-column, multi-row drag keeps the
  //   // `kira-cell-selected` count unambiguous, one cell per row.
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

  //   // Duplicate row(s): non-PK columns copied, PK columns left blank.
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

  // Delete row(s) marks the acted-on rows struck-through, uncommitted.
  await gutterCell(page, 1).click();
  await rightClick(gutterCell(page, 1));
  await page.click('[data-testid="menu-item-delete-row"]');
  await expect(page.locator('[data-testid="grid-row"][data-row="1"]')).toHaveClass(
    /pending-delete/,
  );
  await discardChanges(page);

  // Revert row(s) un-stages a single row's pending edit, without a tab-wide Discard.
  const row0OriginalName = await cellText(page, 0, 'name');
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('reverted via row menu');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  await rightClick(gutterCell(page, 0));
  await page.click('[data-testid="menu-item-revert-row"]');
  await expect(gridCell(page, 0, 'name')).not.toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe(row0OriginalName);

  //   // Header context menu: Sort asc/desc/Clear sort, Hide column/Show all columns, Copy column name/values, plus a trailing
  //   // "Mark column as PII" submenu.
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
  //   // `.slick-sort-indicator` is present on every sortable header; its modifier classes, not its presence, say whether a
  //   // column is sorted.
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

  //   // Local grid copy/paste via Ctrl+C/Ctrl+V: anchor-and-fill, rows beyond the loaded page become new pending inserts. The
  //   // grid binds the platform primary modifier (grid.paste).
  await page.evaluate(() => navigator.clipboard.writeText('typed via paste'));
  await gridCell(page, 0, 'name').click();
  await grid.focus();
  await page.keyboard.press(await primaryChord(page, 'v'));
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('typed via paste');
  await discardChanges(page);

  //   // Two TSV rows from the last existing row: row 2 becomes a staged edit, the row past the loaded page a pending insert.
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

  //   // Regression: pasting again onto the same staged insert row (selected via its gutter, a 'row'-kind selection) updates
  //   // the staged row instead of appending a second one. The gutter lives in the frozen LEFT pane's clone of the row, a
  //   // different subtree than `pastedInsertRow` (the right pane's clone, the only one with `data-testid="grid-row-insert"`);
  //   // `gutterCell`'s page-row-scoped locator reaches it from either pane. An insert row is identified by `kira-row-inserted`
  //   // on the row.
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

  //   // The grid cell's Paste row (Cmd/Ctrl+V handler).
  await page.evaluate(() => navigator.clipboard.writeText('typed via paste menu'));
  await rightClick(gridCell(page, 0, 'name'));
  await expect(page.locator('[data-testid="menu-item-paste-shortcut"]')).toHaveText(
    /^(⌘V|Ctrl\+V)$/,
  );
  await page.click('[data-testid="menu-item-paste"]');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('typed via paste menu');
  await discardChanges(page);

  //   // Ctrl/Cmd+V inside the open cell editor is the browser's paste, not the grid's spread-down paste: a multi-line
  //   // clipboard must not stage rows below, and the editor must hold the line break exactly.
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

  //   // The row menu's Duplicate/Delete shortcuts dispatch through the same rowMenu() builder as a right-click
  //   // (runMenuShortcut), so a keypress produces the same pending-change state as the menu item.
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

  //   // A tab-scoped shortcut prints on the tab menu though the key acts on the active tab, not the right-clicked one.
  await page.locator('[data-testid="tab"]').first().click({ button: 'right' });
  await expect(page.locator('[data-testid="menu-item-close-shortcut"]')).toHaveText(
    /^(⌘W|Ctrl\+W)$/,
  );
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  //   // The project tree's local shortcuts (Copy name, F2 rename, Ctrl/Cmd+D duplicate) dispatch through menuForRow(), the
  //   // builder a right-click uses. The tree's per-row Refresh never prints a shortcut: F5 refreshes the active tab, a
  //   // different command on a different object.
  await openRowMenu(page, '');
  await expect(page.locator('[data-testid="menu-item-refresh-shortcut"]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  const connRow = connectionRow(page, 'Interaction DB');
  await expect(connRow).toHaveCount(1);
  await connRow.click();
  //   // `cn()` folds selected into `bg-select` via a `stateClass` computed, so `aria-selected` is the stable selected-state check.
  await expect(connRow).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press(COPY_KEY);
  expect(await clipboardText(page)).toBe('Interaction DB');

  //   // Rename lives in the connection's file: F2 opens nothing.
  await connRow.click();
  await page.keyboard.press('F2');
  await expect(page.locator('[data-testid="connection-file-dialog"]')).toHaveCount(0);

  //   // Ctrl/Cmd+D last: it leaves an extra connection row (the duplicate), which would make `connectionRow`'s filter
  //   // ambiguous afterwards.
  const connectionCountBefore = await page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .count();
  await connRow.click();
  await page.keyboard.press(DUPLICATE_KEY);
  await expect(page.locator('[data-testid="tree-row"][data-kind="connection"]')).toHaveCount(
    connectionCountBefore + 1,
  );

  //   // An outbound FK-cell click opens a read-only preview popover anchored at the click ("shows the referenced row"); "Open
  //   // in new tab" inside it is the jump (navigateForeignKey). A PK cell ("Referenced by") names tables, plural, with no
  //   // single record to preview, so it has no popover.
  const ordersRow = await findRow(page, ORDERS_PATH);
  await ordersRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'customer_id')).toBeVisible();
  expect(await cellText(page, 0, 'customer_id')).toBe('1');

  //   // Case 1: the popover opens and shows the referenced record, with no new tab.
  let tabCount = await page.locator('[data-testid="tab"]').count();
  await clickCellNav(page, 0, 'customer_id');
  await expect(fkPreview(page)).toBeVisible();
  await expect(fkPreview(page)).toContainText('customers');
  await expect(fkPreview(page)).toContainText('Acme Co');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount);

  //   // Case 2: "Open in new tab" jumps, one click further in.
  await fkPreview(page).locator('[data-testid="fk-preview-open"]').click();
  await expect(fkPreview(page)).toHaveCount(0);
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'name')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'name')).toBe('Acme Co');

  //   // customers.id is referenced by one table (orders.customer_id): a "pk"-kind button, single candidate, direct nav to the
  //   // filtered referencing rows. The button lives in a cell only once hovered or selected, so select the cell first, as
  //   // `clickCellNav` does.
  await gridCell(page, 0, 'id').click();
  await expect(cellNavButton(page, 0, 'id')).toHaveAttribute('data-nav-kind', 'pk');
  tabCount = await page.locator('[data-testid="tab"]').count();
  await cellNavButton(page, 0, 'id').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'customer_id')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1, { timeout: 10_000 });
  expect(await cellText(page, 0, 'customer_id')).toBe('1');

  //   // Self-referencing FK, employees.manager_id -> employees.id. Ada (id 1) has a NULL manager_id: that cell renders no nav
  //   // button (no row to jump to). Her id cell's "Referenced by" is a single candidate (employees) that opens a new tab on
  //   // the same table, filtered to her direct reports.
  const employeesRow = await findRow(page, EMPLOYEES_PATH);
  await employeesRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'manager_id')).toBeVisible();
  expect(await cellText(page, 0, 'name')).toBe('Ada');
  await expect(nullMarker(gridCell(page, 0, 'manager_id'))).toHaveText('NULL');
  await gridCell(page, 0, 'manager_id').click();
  await expect(cellNavButton(page, 0, 'manager_id')).toHaveCount(0);
  //   // Case 5: a NULL source value no-ops: no button and no popover.
  await expect(fkPreview(page)).toHaveCount(0);

  tabCount = await page.locator('[data-testid="tab"]').count();
  await clickCellNav(page, 0, 'id');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(tabCount + 1);
  await expect(grid).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(2, { timeout: 10_000 });
  const reportNames = [await cellText(page, 0, 'name'), await cellText(page, 1, 'name')].sort();
  expect(reportNames).toEqual(['Alan', 'Grace']);

  //   // Row 0 (either direct report; both have manager_id 1) has a nav button on its manager_id cell, and the cell menu
  //   // offers the same navigation as "Go to referenced row" (one shared function, so they cannot disagree).
  await rightClick(gridCell(page, 0, 'manager_id'));
  const fkMenuIds = await menuItemIds(page);
  expect(fkMenuIds.some((id) => id.startsWith('go-to-referenced-'))).toBe(true);
  //   // Case 6: "Edit referenced row", editReferencedRow's only entry point.
  expect(fkMenuIds.some((id) => id.startsWith('edit-referenced-'))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  //   // A row with two outbound FKs (order_items.order_id -> orders, product_id -> products) gets two independent nav
  //   // buttons, each targeting its own table.
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRow.dblclick();
  await expect(grid).toBeVisible();
  await expect(headerCell(page, 'order_id')).toBeVisible();
  await expect(headerCell(page, 'product_id')).toBeVisible();
  expect(await cellText(page, 0, 'order_id')).toBe('1');
  expect(await cellText(page, 0, 'product_id')).toBe('1');

  //   // The cell menu's "Edit referenced row" opens a new tab on the referenced table, puts the caret on its first
  //   // non-primary-key column ('name'; 'id' is products' PK) and enters edit mode; typing stages into that new tab's pending
  //   // set, the existing edit surface.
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

  //   // Real host key handling (Linux), not the page's `navigator.userAgent` (WebKit reports 'Macintosh'): select-all in
  //   // Monaco is the browser's native binding, not an isMac-gated shortcut. Mirrors cell-editor.spec.ts's SELECT_ALL.
  const SELECT_ALL = process.platform === 'darwin' ? 'Meta+A' : 'Control+A';
  await cellEditorPanel.locator('.view-lines').click();
  await page.keyboard.press(SELECT_ALL);
  await page.keyboard.type('"Deluxe Widget"');
  await page.keyboard.press(await primaryChord(page, 'Enter'));
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 0, 'name')).toBe('"Deluxe Widget"');

  //   // Case 2 again: order_id's "Open in new tab".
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

  //   // No matching row. Orders row 1's customer_id (2) filtered against customers comes back empty (an orphaned FK value, or
  //   // the row deleted since the page loaded); "Open in new tab" stays offered.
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
