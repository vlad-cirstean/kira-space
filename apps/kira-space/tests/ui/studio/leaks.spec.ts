import type { Locator, Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { connectionCreateArgs, createConnection, openConsoleFromMenu } from './support/connect';
import { acceptConfirm } from './support/dialogs';
import { typeInto } from './support/editor';
import { explainSnap } from './support/explainContract';
import {
  APP_PATH,
  DB_PATH,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { closeAllTabs } from './support/tabs';
import { expandRow, findRow, openRowMenu } from './support/tree';

// Leak-sweep regression spec. Scenarios 1-3 port; scenarios 4-5 and scenario 3's relaunch tail do not.
//
// Ports (scenarios 1-3): `window.__kiraRetainedBytes` and `window.__kiraTreeConnectionIds` (main.ts) are pure
// `apps/kira-space/frontend/src` globals (five page stores' byte bookkeeping; the tree store's known-connection-id set),
// independent of whatever answers the data-plane stream. Opening/closing tabs, deleting a connection and the tree purging
// its dead connection's state are renderer work; the mock answers only the few distinct (op, payload) requests issued.
//
// Does not port:
//   - Scenario 3's final third (change page size, `relaunch()`, confirm the tab and page-size survived) is cross-process
//     SQLite persistence, which `tests/ui/fixtures.ts` rules out for this tier. `deleteConnection()` (state/connections.ts)
//     only calls `control.connectionsDelete` and filters local state; `tabsSave` is one of `mockRuntime.ts`'s
//     `WILDCARD_DEFAULTS` (an unconditional `null` echo), so a regression in that save path (a stale `connection_id` save
//     after a sibling connection's deletion) is invisible to a mock that persists and constrains nothing. The regression
//     is Go-side (`apps/kira-space/internal/storage/repos/tabs.go`); `tabs_test.go` covers null-connection-id and bad-row
//     handling but not that stale save, a named gap for a Go test.
//   - Scenarios 4 ("L3 is bounded") and 5 ("clearing the cache resets the hit rate") read `window.__kiraCacheStats` and
//     drive `window.__kiraCount`, wrappers over `data.count()`/`data.cacheStats()` (`bridge/data.ts`), real `DATA_OP`
//     requests whose subject (`src/engine/cache/counts.ts`'s L3 `ByteLru` eviction bound, `pages.ts`'s L2 counters and their
//     reset on `clearPages()`) lives in the `engine` child process, not the frontend. A mock could only echo a hand-picked
//     number, making the bound or reset true by fixture construction. `tests/unit/engine-cache.spec.ts` replaces both with
//     a direct test of `counts.ts`/`pages.ts`: the exact 2 048-entry L3 bound and the counters resetting on `clearPages()`.
//
// Fixtures: `window.kira.connectionsCreate(...)` became the real connection-dialog flow. The console `run all` scenario's
// `generate_series(1, 5000)` result is a real capture (`execute` step): one `n int4` column, 5 000 rows, `hasMore: false`,
// so the adapter's raw `execute` path has no server-side row cap and the scenario retains real bytes.
// `openDefinitionFromMenu`'s `app.order_items` definition is a real capture (`definition` step).

function connectionRootRow(page: Page, name: string): Locator {
  return page.locator('[data-testid="tree-row"][data-kind="connection"]').filter({ hasText: name });
}

async function connectAndExpand(page: Page, name: string): Promise<void> {
  const root = connectionRootRow(page, name);
  await expect(root).toBeVisible();
  await root.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(root.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await root.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
}

async function openDefinitionFromMenu(page: Page, path: string): Promise<void> {
  await openRowMenu(page, path);
  await page.click('[data-testid="menu-item-open-definition"]');
}

async function retainedBytes(page: Page): Promise<number> {
  return page.evaluate(() => window.__kiraRetainedBytes?.() ?? -1);
}

// The retention probe — asserted for exact-baseline equality the same way retainedBytes()
// above is, but over the structures that hook cannot see (decode/view caches, the document parse
// cache, per-tab search matches, distinct retained frame buffers). `toEqual` on the whole object
// is deliberate: any one field drifting from baseline is a genuine regression.
async function retention(page: Page): Promise<unknown> {
  return page.evaluate(() => window.__kiraRetention?.() ?? null);
}

async function waitForGrid(page: Page): Promise<void> {
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect
    .poll(async () => page.locator('[data-testid="grid-gutter-cell"]').count(), { timeout: 15_000 })
    .toBeGreaterThan(0);
}

const CONN_A = 'conn-leaks-a';
const CONN_B = 'conn-leaks-b';
const SUMMARY_A = postgresConnectionSummary(CONN_A, 'Leaks A', 'blue');
const SUMMARY_B = postgresConnectionSummary(CONN_B, 'Leaks B', 'magenta');
const FIXTURE_A = orderItemsFixture(CONN_A);
const FIXTURE_B = orderItemsFixture(CONN_B);

// Real capture (scripts/capture-postgres-tree.ts's `execute` step, this session) — a raw
// `generate_series` execute has no server-side row cap: all 5 000 rows come back in one page,
// `hasMore: false`, `strategy: 'offset'`.
const GENERATE_SERIES_PAGE: LogicalPage = {
  kind: 'tabular',
  columns: [
    {
      name: 'n',
      dataType: 'int4',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
  ],
  rows: Array.from({ length: 5000 }, (_, i) => [String(i + 1)]),
  position: {
    offset: 0,
    pageSize: 5000,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'offset',
  },
  truncatedCells: 0,
};

// Real capture (scripts/capture-postgres-tree.ts's `definition` step, this session).
const ORDER_ITEMS_DEFINITION = {
  path: ORDER_ITEMS_PATH,
  kind: 'table' as const,
  qualifiedName: 'app.order_items',
  statements: [
    'CREATE SEQUENCE app.order_items_id_seq',
    "CREATE TABLE app.order_items (\n  id integer DEFAULT nextval('app.order_items_id_seq'::regclass) NOT NULL,\n  order_id integer NOT NULL,\n  product_id integer NOT NULL,\n  quantity integer DEFAULT 1 NOT NULL\n)",
    'ALTER SEQUENCE app.order_items_id_seq OWNED BY app.order_items.id',
    'ALTER TABLE app.order_items ADD CONSTRAINT order_items_pkey PRIMARY KEY (id)',
    'ALTER TABLE app.order_items ADD CONSTRAINT order_items_quantity_positive CHECK (quantity > 0)',
    'ALTER TABLE app.order_items ADD CONSTRAINT order_items_order_id_fkey FOREIGN KEY (order_id) REFERENCES app.orders(id)',
    'ALTER TABLE app.order_items ADD CONSTRAINT order_items_product_id_fkey FOREIGN KEY (product_id) REFERENCES app.products(id)',
    'CREATE UNIQUE INDEX order_items_order_product_idx ON app.order_items USING btree (order_id, product_id)',
  ],
  language: 'sql' as const,
  origin: 'composed' as const,
  notes: [
    'Composed from catalog metadata: triggers, row-level security policies, grants, ownership, storage parameters, tablespaces and non-default column collations are not included.',
  ],
  constraints: [
    { name: 'order_items_pkey', type: 'primaryKey' as const, definition: 'PRIMARY KEY (id)' },
    {
      name: 'order_items_quantity_positive',
      type: 'check' as const,
      definition: 'CHECK (quantity > 0)',
    },
    {
      name: 'order_items_order_id_fkey',
      type: 'foreignKey' as const,
      definition: 'FOREIGN KEY (order_id) REFERENCES app.orders(id)',
    },
    {
      name: 'order_items_product_id_fkey',
      type: 'foreignKey' as const,
      definition: 'FOREIGN KEY (product_id) REFERENCES app.products(id)',
    },
  ],
  documentSchema: null,
  sections: [],
  generatedAt: '2026-08-30T19:09:27.825Z',
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Leaks A', 'blue'),
    response: SUMMARY_A,
  },
  ...FIXTURE_A.control,
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Leaks B', 'magenta'),
    response: SUMMARY_B,
  },
  ...FIXTURE_B.control,
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONN_A, path: ORDER_ITEMS_PATH, refresh: false, tabId: null },
    response: { definition: ORDER_ITEMS_DEFINITION, source: 'server' },
  },
  // The plan Go returns for Explain (the console-explain contract); the retention check below
  // only needs one plan to land in explainResults.ts's store.
  explainSnap('pg#flagged'),
  { channel: IPC.connectionsDelete, args: { id: CONN_A }, response: null },
];

const PORT: PortSnapshot[] = [
  ...FIXTURE_A.port,
  ...FIXTURE_B.port,
  {
    op: DATA_OP.execute,
    payload: {
      connectionId: CONN_A,
      path: ORDER_ITEMS_PATH,
      statements: ['SELECT * FROM generate_series(1, 5000) AS n'],
    },
    response: { kind: 'execute', pages: [GENERATE_SERIES_PAGE] },
  },
];

test('leak sweep — tab/store symmetry, connection delete purges the tree', async ({ relaunch }) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  await createConnection(page, 'postgres', 'Leaks A');

  await connectAndExpand(page, 'Leaks A');

  // --- scenario 1: tab open/close symmetry across all five page stores -------
  // A data tab and a console tab (with a large result set) both retain bytes in one of the five
  // stores this file's own `__kiraRetainedBytes` sums; a definition tab retains none of them but
  // must still close cleanly alongside the other two.
  const baseline1 = await retainedBytes(page);
  const retentionBaseline1 = await retention(page);

  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  await expect(consoleView).toBeVisible();
  await typeInto(consoleView, page, 'SELECT * FROM generate_series(1, 5000) AS n;');
  await page.click('[data-testid="console-run-all"]');
  await expect(consoleView.locator('[data-testid="console-result-grid"]')).toHaveCount(1);
  // P12 round 1 finding #10: explainResults.ts's own plan store is invisible to
  // __kiraRetainedBytes entirely (it isn't a page store) — only __kiraRetention's `explainPlans`
  // field sees it, so this is the one action in this scenario that actually exercises it.
  await page.click('[data-testid="console-explain"]');
  await expect(consoleView.locator('[data-testid="explain-result-view"]')).toBeVisible();
  expect((await retention(page)) as { explainPlans: number }).toMatchObject({ explainPlans: 1 });

  await openDefinitionFromMenu(page, ORDER_ITEMS_PATH);
  await expect(page.locator('[data-testid="definition-view"]')).toBeVisible();

  expect(await retainedBytes(page)).toBeGreaterThan(baseline1);

  await closeAllTabs(page);
  expect(await retainedBytes(page)).toBe(baseline1);
  expect(await retention(page)).toEqual(retentionBaseline1);

  // --- scenario 2: runtime records are released (F4) -------------------------------------------
  const baseline2 = await retainedBytes(page);
  const retentionBaseline2 = await retention(page);
  for (let i = 0; i < 20; i++) {
    await openRowMenu(page, ORDER_ITEMS_PATH);
    await page.click('[data-testid="menu-item-open-data-new-tab"]');
    await waitForGrid(page);
  }
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(20);
  await closeAllTabs(page);
  expect(await retainedBytes(page)).toBe(baseline2);
  expect(await retention(page)).toEqual(retentionBaseline2);

  // A freshly re-opened tab starts from a default runtime: no stale count, nothing counted yet.
  // P104 §6.2: the count button's tooltip moved off data-kira-tip onto the real Tooltip system
  // (DataToolbar.vue, Stream B's own file) -- hover to read its now-hover-revealed content instead.
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);
  const freshCountButton = page.locator('[data-testid="toolbar-count"]');
  await expect(freshCountButton).not.toHaveClass(/stale/);
  await freshCountButton.hover();
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText('Count all rows');
  await page.mouse.move(0, 0);
  await closeAllTabs(page);

  // --- scenario 3: deleting a connection closes its tabs and purges the tree (F6/D6) -----------
  // The relaunch-persistence tail of the original scenario 3 is dropped — see this file's own
  // header comment.
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);

  // Collapse A's own root before B exists — A's descendant rows share the exact same `data-path`
  // values B will render, and findRow/expandRow match on `data-path` alone (tabs.spec.ts's own
  // convention, for the identical reason).
  await connectionRootRow(page, 'Leaks A').locator('[data-testid="tree-twisty"]').click();

  await createConnection(page, 'postgres', 'Leaks B');

  await connectAndExpand(page, 'Leaks B');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(3);

  expect(await page.evaluate(() => window.__kiraTreeConnectionIds?.())).toContain(CONN_A);

  await connectionRootRow(page, 'Leaks A').click({ button: 'right' });
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);
  await expect(connectionRootRow(page, 'Leaks A')).toHaveCount(0, { timeout: 10_000 });

  // P57 M5 finding: the rest of the original scenario ("A's two tabs are gone" and "the tree
  // store no longer holds A's connection id") does not port. Both are wired to the
  // `connectionsChanged` *event* specifically, not to a reactive watch over the local state
  // `deleteConnection()` already updates directly:
  //   - state/tabs.ts's stale-tab-close (D7) subscribes `control.onConnectionsChanged`.
  //   - project/state/tree.ts's own `knownConnectionIds` pruning (its own comment: "onConnectionsChanged
  //     (below) rather than off deleteConnection() directly, so every deletion...") is the same
  //     deliberate design, not an accident either half could route around.
  // `mockRuntime.ts` answers control-plane requests only — it has no `Events.On` analogue at all
  // (the same structural gap `tests/ui/interaction.spec.ts`'s own header comment already names for
  // its dropped Operations-panel scenario) — so this channel never fires here, and neither
  // consumer ever prunes. The row disappearing above is a genuinely different, direct-state code
  // path (confirmed real, not a mock artifact) and is as much of F6/D6 as this tier can verify.
});
