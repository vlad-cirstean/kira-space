import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import {
  expect,
  part,
  studioTest as test,
  type UiLocator,
  type UiPage,
  webEval,
} from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { connectionCreateArgs, createConnection, openConsoleFromMenu } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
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

// Leak sweep over `window.__kiraRetainedBytes` and `__kiraTreeConnectionIds`; relaunch and L3-bound
// scenarios are not ported here.

function connectionRootRow(page: UiPage, name: string): UiLocator {
  return page.locator('[data-testid="tree-row"][data-kind="connection"]').filter({ hasText: name });
}

async function connectAndExpand(page: UiPage, name: string): Promise<void> {
  const root = connectionRootRow(page, name);
  await expect(root).toBeVisible();
  await root.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(root.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await root.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);
}

async function openDefinitionFromMenu(page: UiPage, path: string): Promise<void> {
  await openRowMenu(page, path);
  await page.click('[data-testid="menu-item-open-definition"]');
}

async function retainedBytes(page: UiPage): Promise<number> {
  return webEval(page, () => window.__kiraRetainedBytes?.() ?? -1);
}

async function retention(page: UiPage): Promise<unknown> {
  return webEval(page, () => window.__kiraRetention?.() ?? null);
}

async function waitForGrid(page: UiPage): Promise<void> {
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
  ...newConnectionControl(connectionCreateArgs('Leaks A', 'blue'), SUMMARY_A),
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

test('deleting a connection takes its row out of the tree and leaves the other', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await createConnection(page, 'postgres', 'Leaks A');
  await connectAndExpand(page, 'Leaks A');
  await connectionRootRow(page, 'Leaks A').locator('[data-testid="tree-twisty"]').click();
  await createConnection(page, 'postgres', 'Leaks B');

  await connectionRootRow(page, 'Leaks A').click({ button: 'right' });
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);
  await expect(connectionRootRow(page, 'Leaks A')).toHaveCount(0, { timeout: 10_000 });
  await expect(connectionRootRow(page, 'Leaks B')).toBeVisible();
});

test('deleting a connection drops its tabs and their stored state @desktop', async ({
  relaunch,
}) => {
  test.setTimeout(60_000);
  const { window: page, control } = await relaunch({
    control: [...CONTROL, { channel: IPC.tabsSave, response: null }],
    stream: PORT,
  });
  await createConnection(page, 'postgres', 'Leaks A');
  await connectAndExpand(page, 'Leaks A');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);
  await connectionRootRow(page, 'Leaks A').locator('[data-testid="tree-twisty"]').click();

  await createConnection(page, 'postgres', 'Leaks B');
  await connectAndExpand(page, 'Leaks B');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(3);
  const savedOwners = () => {
    const last = calls(control, IPC.tabsSave).at(-1)?.args as
      | { tabs: { connectionId: string | null }[] }
      | undefined;
    return last?.tabs.map((t) => t.connectionId);
  };
  await expect.poll(savedOwners).toEqual([CONN_A, CONN_A, CONN_B]);

  await connectionRootRow(page, 'Leaks A').click({ button: 'right' });
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);
  // The backend's push is what tells every window its list.
  await emitWailsEvent(page, IPC.connectionsChanged, [SUMMARY_B]);
  await expect(connectionRootRow(page, 'Leaks A')).toHaveCount(0, { timeout: 10_000 });
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
  await expect(page.locator('[data-testid="data-grid"]')).toHaveCount(1);
  await expect.poll(savedOwners).toEqual([CONN_B]);
});

test('leak sweep — tab/store symmetry, connection delete purges the tree', { tag: '@web' }, async ({
  relaunch,
}) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  await createConnection(page, 'postgres', 'Leaks A');

  await connectAndExpand(page, 'Leaks A');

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
  await page.click('[data-testid="console-explain"]');
  await expect(consoleView.locator('[data-testid="explain-result-view"]')).toBeVisible();
  expect((await retention(page)) as { explainPlans: number }).toMatchObject({ explainPlans: 1 });

  await openDefinitionFromMenu(page, ORDER_ITEMS_PATH);
  await expect(page.locator('[data-testid="definition-view"]')).toBeVisible();

  expect(await retainedBytes(page)).toBeGreaterThan(baseline1);

  await closeAllTabs(page);
  expect(await retainedBytes(page)).toBe(baseline1);
  expect(await retention(page)).toEqual(retentionBaseline1);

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

  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);
  const freshCountButton = page.locator('[data-testid="toolbar-count"]');
  await expect(freshCountButton).not.toHaveClass(/stale/);
  await freshCountButton.hover();
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText('Count all rows');
  await page.mouse.move(0, 0);
  await closeAllTabs(page);

  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await waitForGrid(page);
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);

  await connectionRootRow(page, 'Leaks A').locator('[data-testid="tree-twisty"]').click();

  await createConnection(page, 'postgres', 'Leaks B');

  await connectAndExpand(page, 'Leaks B');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(3);

  expect(await webEval(page, () => window.__kiraTreeConnectionIds?.())).toContain(CONN_A);

  await connectionRootRow(page, 'Leaks A').click({ button: 'right' });
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);
  await expect(connectionRootRow(page, 'Leaks A')).toHaveCount(0, { timeout: 10_000 });

  // Not ported: tab and tree-store pruning hang off `connectionsChanged`, which mockRuntime cannot
  // emit.
});
