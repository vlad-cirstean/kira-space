import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, part, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { expectOn } from '../support/toggleGroup';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { editorText } from './support/editorText';
import {
  APP_PATH,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { expandRow, findRow, openRowMenu, settleFrames } from './support/tree';

// `kira.control.log()` logs every call the mock answers, hit or miss, since the mock has no real
// caching.

const CONNECTION_ID = 'conn-definition';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Definition DB', 'blue');
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const WIDE_TABLE_PATH = `${APP_PATH}/table:wide_table`;
const ORDER_SUMMARY_PATH = `${APP_PATH}/view:order_summary`;
const CUSTOMER_TOTALS_PATH = `${APP_PATH}/matview:customer_totals`;
const INVOICE_SEQ_PATH = `${APP_PATH}/sequence:invoice_number_seq`;
const FULL_NAME_PATH = `${APP_PATH}/function:full_name`;
const VIEWS_FOLDER_PATH = `${APP_PATH}#view`;
const MATVIEWS_FOLDER_PATH = `${APP_PATH}#matview`;
const SEQUENCES_FOLDER_PATH = `${APP_PATH}#sequence`;
const FUNCTIONS_FOLDER_PATH = `${APP_PATH}#function`;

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
  generatedAt: '2026-01-01T00:00:00.000Z',
};

const WIDE_TABLE_DEFINITION = {
  path: WIDE_TABLE_PATH,
  kind: 'table' as const,
  qualifiedName: 'app.wide_table',
  statements: [
    'CREATE SEQUENCE app.wide_table_id_seq',
    "CREATE TABLE app.wide_table (\n  id bigint DEFAULT nextval('app.wide_table_id_seq'::regclass) NOT NULL\n)",
    'ALTER TABLE app.wide_table ADD CONSTRAINT wide_table_pkey PRIMARY KEY (id)',
  ],
  language: 'sql' as const,
  origin: 'composed' as const,
  notes: [
    'Composed from catalog metadata: triggers, row-level security policies, grants, ownership, storage parameters, tablespaces and non-default column collations are not included.',
  ],
  constraints: [
    { name: 'wide_table_pkey', type: 'primaryKey' as const, definition: 'PRIMARY KEY (id)' },
  ],
  documentSchema: null,
  sections: [],
  generatedAt: '2026-01-01T00:00:00.000Z',
};

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(connectionCreateArgs('Definition DB', 'blue'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, refresh: false, tabId: null },
    response: { definition: ORDER_ITEMS_DEFINITION, source: 'server' },
  },
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, refresh: false, tabId: null },
    response: { definition: ORDER_ITEMS_DEFINITION, source: 'cache' },
  },
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, refresh: true, tabId: null },
    response: { definition: ORDER_ITEMS_DEFINITION, source: 'server' },
  },
  {
    channel: IPC.treeDefinition,
    args: { connectionId: CONNECTION_ID, path: WIDE_TABLE_PATH, refresh: false, tabId: null },
    response: { definition: WIDE_TABLE_DEFINITION, source: 'server' },
  },
];

async function switchToSource(view: import('@workbench/testing/ui/driver/api').UiLocator) {
  await view.locator('[data-testid="definition-pane-source"]').click();
  await expect(view.locator(part('editor-host'))).toBeVisible();
}

async function switchToStructure(view: import('@workbench/testing/ui/driver/api').UiLocator) {
  await view.locator('[data-testid="definition-pane-structure"]').click();
}

test('Definition tab — Structure/Source, columns menu, notes, read-only, cache and refresh', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page, 'Definition DB', 'blue');

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const orderItemsTab = page.locator('[data-testid="tab"][data-active="true"]');
  await expect(orderItemsTab).toHaveAttribute('data-tab-kind', 'definition');
  const orderItemsTabId = (await orderItemsTab.getAttribute('data-tab-id')) as string;

  const definitionView = page.locator('[data-testid="definition-view"]');
  await expect(definitionView).toBeVisible();
  await expect(definitionView).toHaveAttribute('data-path', ORDER_ITEMS_PATH);
  await expect(definitionView).toHaveAttribute('data-origin', 'composed', { timeout: 15_000 });
  await expect(definitionView).toHaveAttribute('data-source', 'server');
  await expectOn(definitionView.locator('[data-testid="definition-pane-structure"]'));
  await expect(definitionView.locator(part('editor-host'))).toHaveCount(0);

  const columnsSection = definitionView.locator('[data-testid="definition-columns"]');
  await expect(columnsSection).toBeVisible();
  await expect(columnsSection).toContainText('id');
  await expect(definitionView.locator('[data-testid="definition-indexes"]')).toBeVisible();
  const constraintsSection = definitionView.locator('[data-testid="definition-constraints"]');
  await expect(constraintsSection).toBeVisible();
  await expect(constraintsSection).toContainText('PK');
  await expect(constraintsSection).toContainText('FK');
  await expect(constraintsSection).toContainText('Check');

  const idColumnRow = columnsSection
    .getByRole('row')
    .filter({ has: page.getByText('id', { exact: true }) });
  await idColumnRow.scrollIntoViewIfNeeded();
  await settleFrames(page);
  await idColumnRow.click({ button: 'right' });
  const contextMenu = page.locator('[data-testid="context-menu"]');
  await expect(contextMenu).toBeVisible();
  const menuIds = await Promise.all(
    (await contextMenu.locator(':scope > *').all()).map(async (el) =>
      ((await el.getAttribute('data-testid')) ?? '').replace('menu-item-', ''),
    ),
  );
  expect(menuIds).toEqual(['copy-name', 'add-to-projection', 'sort-by']);
  await page.click('[data-testid="menu-item-add-to-projection"]');
  const dataTabAfterProjection = page.locator('[data-testid="tab"][data-active="true"]');
  await expect(dataTabAfterProjection).toHaveAttribute('data-tab-kind', 'data');
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();

  await page.locator(`[data-testid="tab"][data-tab-id="${orderItemsTabId}"]`).click();
  await expect(definitionView).toBeVisible();

  await expandRow(page, VIEWS_FOLDER_PATH);
  await expandRow(page, MATVIEWS_FOLDER_PATH);
  await expandRow(page, SEQUENCES_FOLDER_PATH);
  await expandRow(page, FUNCTIONS_FOLDER_PATH);

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await expect(page.locator('[data-testid="menu-item-open-definition"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, ORDER_SUMMARY_PATH);
  await expect(page.locator('[data-testid="menu-item-open-definition"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, CUSTOMER_TOTALS_PATH);
  await expect(page.locator('[data-testid="menu-item-open-definition"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, INVOICE_SEQ_PATH);
  await expect(page.locator('[data-testid="menu-item-open-definition"]')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await openRowMenu(page, FULL_NAME_PATH);
  await expect(page.locator('[data-testid="menu-item-open-definition"]')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await switchToSource(definitionView);
  await expectOn(definitionView.locator('[data-testid="definition-pane-source"]'));
  expect(await editorText(definitionView)).toContain('CREATE TABLE app.order_items');
  expect(
    await definitionView.locator(`${part('editor-lines')} ${part('editor-token-span')}`).count(),
  ).toBeGreaterThan(0);

  await page.click('[data-testid="definition-search-toggle"]');
  const findBar = definitionView.locator('[data-testid="http-find-bar"]');
  await expect(findBar).toBeVisible();
  await page.fill('[data-testid="http-find-input"]', 'PRIMARY KEY');
  await expect(definitionView.locator('[data-testid="http-find-count"]')).toContainText('1 of 1');
  await page.keyboard.press('Escape');
  await expect(findBar).toHaveCount(0);

  await switchToStructure(definitionView);
  await page.click('[data-testid="definition-search-toggle"]');
  const structureFilter = definitionView.locator('[data-testid="definition-structure-filter"]');
  await expect(structureFilter).toBeVisible();
  await structureFilter.fill('quantity');
  await expect(columnsSection).toContainText('quantity');
  await expect(columnsSection).not.toContainText('order_id');
  await structureFilter.fill('');
  await expect(columnsSection).toContainText('order_id');
  await switchToSource(definitionView);

  const beforeType = await editorText(definitionView);
  await definitionView.locator(part('editor-lines')).click();
  await page.keyboard.type('DROP TABLE x;');
  expect(await editorText(definitionView)).toBe(beforeType);
  await expect(definitionView).toHaveAttribute('data-read-only-reason', 'definition-not-editable');

  await expect(page.locator('[data-testid="definition-notes"]')).toContainText(/trigger/i);

  await openRowMenu(page, WIDE_TABLE_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  await expect(page.locator('[data-testid="definition-view"]')).toHaveAttribute(
    'data-path',
    WIDE_TABLE_PATH,
  );

  await page.locator(`[data-testid="tab"][data-tab-id="${orderItemsTabId}"]`).click();
  await expect(definitionView).toHaveAttribute('data-path', ORDER_ITEMS_PATH);

  await page
    .locator(`[data-testid="tab"][data-tab-id="${orderItemsTabId}"] [data-testid="tab-close"]`)
    .click();
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  await expect(definitionView).toHaveAttribute('data-path', ORDER_ITEMS_PATH);
  await expect(definitionView).toHaveAttribute('data-source', 'cache');

  await page.click('[data-testid="definition-refresh"]');
  await expect(definitionView).toHaveAttribute('data-source', 'server');

  const tabsBefore = await page.locator('[data-testid="tab"]').count();
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  expect(await page.locator('[data-testid="tab"]').count()).toBe(tabsBefore);
  await expect(page.locator('[data-testid="tab"][data-active="true"]')).toHaveAttribute(
    'data-tab-kind',
    'definition',
  );

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  const dataTab = page.locator('[data-testid="tab"][data-active="true"]');
  await expect(dataTab).toHaveAttribute('data-tab-kind', 'data');
  const dataTabId = (await dataTab.getAttribute('data-tab-id')) as string;
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  const currentDefinitionTab = page
    .locator('[data-testid="tab"][data-tab-kind="definition"]')
    .first();
  const currentDefinitionTabId = (await currentDefinitionTab.getAttribute('data-tab-id')) as string;
  expect(currentDefinitionTabId).not.toBe(dataTabId);
  await currentDefinitionTab.click();
  await expect(page.locator('[data-testid="definition-view"]')).toBeVisible();
  await expect(page.locator('[data-testid="data-grid"]')).toHaveCount(0);

  await page.locator(`[data-testid="tab"][data-tab-id="${dataTabId}"]`).click();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="definition-view"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="cell-editor"]')).toHaveCount(0);

  await currentDefinitionTab.click();
  await expect(page.locator('[data-testid="definition-view"]')).toBeVisible();
});

test('Definition tab — tree grouping: folders collapsed by default, zero-IPC expand', async ({
  relaunch,
}) => {
  const RO_CONNECTION_ID = 'conn-definition-grouping';
  const RO_FIXTURE = orderItemsFixture(RO_CONNECTION_ID);
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        connectionCreateArgs('Grouping DB', 'green'),
        postgresConnectionSummary(RO_CONNECTION_ID, 'Grouping DB', 'green'),
      ),
      ...RO_FIXTURE.control,
    ],
    stream: RO_FIXTURE.port,
  });
  await connectAndExpand(page, 'Grouping DB', 'green');

  const wideTableRow = await findRow(page, WIDE_TABLE_PATH);
  await expect(wideTableRow).toBeVisible();
  await expect(wideTableRow.locator('[data-testid="tree-twisty"]')).not.toBeVisible();

  for (const path of [
    VIEWS_FOLDER_PATH,
    MATVIEWS_FOLDER_PATH,
    SEQUENCES_FOLDER_PATH,
    FUNCTIONS_FOLDER_PATH,
  ]) {
    const folder = await findRow(page, path);
    await expect(folder).toBeVisible();
    await expect(folder).toHaveAttribute('data-kind', 'group');
  }

  expect(await page.locator(`[data-path="${INVOICE_SEQ_PATH}"]`).count()).toBe(0);
  await (await findRow(page, SEQUENCES_FOLDER_PATH)).locator('[data-testid="tree-twisty"]').click();
  await expect(await findRow(page, INVOICE_SEQ_PATH)).toBeVisible();
});

// J-DEF-010, UI half: this replays the definition and compares the bytes Copy writes.
test('Definition tab — Copy writes the contract DDL bytes', async ({ relaunch }) => {
  const DEFINITION = {
    ...contract<Record<string, unknown>>('studio-definition', 'pg#definition'),
    path: ORDER_ITEMS_PATH,
    generatedAt: '2026-01-01T00:00:00.000Z',
  };
  const COPY = contract<string>('studio-definition', 'pg#copy');
  const COPY_ID = 'conn-definition-copy';
  const COPY_FIXTURE = orderItemsFixture(COPY_ID);
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        connectionCreateArgs('Definition Copy DB', 'blue'),
        postgresConnectionSummary(COPY_ID, 'Definition Copy DB', 'blue'),
      ),
      ...COPY_FIXTURE.control,
      {
        channel: IPC.treeDefinition,
        args: { connectionId: COPY_ID, path: ORDER_ITEMS_PATH, refresh: false, tabId: null },
        response: { definition: DEFINITION, source: 'server' },
      },
    ],
    stream: COPY_FIXTURE.port,
  });
  await connectAndExpand(page, 'Definition Copy DB', 'blue');
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const view = page.locator('[data-testid="definition-view"]');
  await expect(view).toHaveAttribute('data-origin', 'composed', { timeout: 15_000 });

  await switchToSource(view);
  await installClipboardSpy(page);
  await page.click('[data-testid="definition-copy"]');
  await expect.poll(() => lastClipboardWrite(page)).toBe(COPY);
});

// The web's definition rows take no focus, so only the desktop app is stepped through by keys.
test('Definition tab — the columns by keys @desktop', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page, 'Definition DB', 'blue');
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const rows = page
    .locator('[data-testid="definition-columns"]')
    .locator('[data-testid="definition-row"]');
  await expect(rows).toHaveCount(4);

  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Shift+F10');
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  await expect(rows.nth(1)).toBeFocused();
});
