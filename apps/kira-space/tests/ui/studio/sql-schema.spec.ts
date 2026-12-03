import type { Locator, Page } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { createConnection, openConsoleFromMenu } from './support/connect';
import { postgresCreateArgs } from './support/connectionArgs';
import { hoverWord, typeInto } from './support/editor';
import { editorText } from './support/editorText';
import {
  APP_PATH,
  appSchemaColumnsSnapshot,
  connectAndExpandControl,
  DB_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, expandRow, openRowMenu } from './support/tree';

async function connectPostgresOnly(page: Page, name: string, _color: string): Promise<void> {
  await createConnection(page, 'postgres', name);

  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
}

async function connectAndExpandPostgres(page: Page, name: string, _color: string): Promise<void> {
  await createConnection(page, 'postgres', name);

  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
}

async function clearAndType(view: Locator, page: Page, text: string): Promise<void> {
  await view.locator('.view-lines').click();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await page.keyboard.type(text);
}

const TWO_TABLE_DDL = `CREATE TABLE users (
  id integer PRIMARY KEY,
  name text NOT NULL
);
CREATE TABLE orders (
  id integer PRIMARY KEY,
  user_id integer REFERENCES users(id),
  total numeric(10,2)
);`;

test('Schema (DDL)… dialog stages until Save (D3)', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-sql-schema-1';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    {
      channel: IPC.schemaSet,
      args: { connectionId: CONNECTION_ID, ddl: TWO_TABLE_DDL },
      response: {
        connectionId: CONNECTION_ID,
        ddl: TWO_TABLE_DDL,
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');

  const dialog = page.locator('[data-testid="schema-dialog"]');
  const summary = page.locator('[data-testid="schema-parse-summary"]');
  async function openSchemaDialog(): Promise<void> {
    await openRowMenu(page, '');
    await page.click('[data-testid="menu-item-schema"]');
    await expect(dialog).toBeVisible();
  }

  await openSchemaDialog();
  await typeInto(dialog, page, TWO_TABLE_DDL, { paste: true });
  await expect(summary).toContainText('2 tables, 5 columns');
  await page.click('[data-testid="schema-dialog-close"]');
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog).toHaveCount(0);

  // Reopening after Discard shows the empty document: Discard dropped the typed draft and nothing was saved.
  await openSchemaDialog();
  expect(await editorText(dialog)).toBe('');
  await expect(summary).not.toContainText('tables');

  await typeInto(dialog, page, TWO_TABLE_DDL, { paste: true });
  const opsBeforeSave = control.log().length;
  await page.locator('[data-slot="dialog-footer"] button', { hasText: /^Save$/ }).click();
  await expect(dialog).toHaveCount(0);
  expect(control.log().length).toBeGreaterThan(opsBeforeSave);

  await openSchemaDialog();
  await expect.poll(() => editorText(dialog)).toContain('CREATE TABLE users');
  await expect(summary).toContainText('2 tables, 5 columns');
});

test('the Schema (DDL) editor now offers keyword completion (P4)', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-sql-schema-ddl-autocomplete';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'red');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'red'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'red');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-schema"]');
  const dialog = page.locator('[data-testid="schema-dialog"]');
  await expect(dialog).toBeVisible();

  await dialog.locator('.view-lines').click();
  await page.keyboard.type('sel');
  const tooltip = page.locator('.suggest-widget.visible');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('SELECT');
});

// A rejected schemaSet used to become an unhandled rejection from a template @click, leaving the dialog open with nothing shown.
test('a rejected Save shows the error and leaves the dialog open', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-sql-schema-save-error';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    {
      channel: IPC.schemaSet,
      args: { connectionId: CONNECTION_ID, ddl: TWO_TABLE_DDL },
      error: { code: 'E_QUERY', message: 'schema write failed' },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');

  const dialog = page.locator('[data-testid="schema-dialog"]');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-schema"]');
  await expect(dialog).toBeVisible();

  await dialog.locator('.view-lines').click();
  await page.keyboard.type(TWO_TABLE_DDL);
  await page.locator('[data-slot="dialog-footer"] button', { hasText: /^Save$/ }).click();

  await expect(dialog.locator('[data-testid="schema-save-error"]')).toContainText(
    'schema write failed',
  );
  await expect(dialog).toBeVisible();
});

test('SQL console completes tables, columns and aliases once a DDL document exists (D5/F2)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-2';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    // Seed the DDL document directly; this test is about what a saved document does to the console.
    {
      channel: IPC.schemaGet,
      args: { connectionId: CONNECTION_ID },
      response: {
        connectionId: CONNECTION_ID,
        ddl: TWO_TABLE_DDL,
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select * from ');
  await page.keyboard.press('Control+Space');
  const tooltip = page.locator('.suggest-widget.visible');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('users');
  await expect(tooltip).toContainText('orders');
  await page.keyboard.press('Escape');

  // Keyword completion still fires and uppercases: the schema source must not drop lang-sql's keyword source.
  await clearAndType(view, page, 'sel');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('SELECT');
  await page.keyboard.press('Escape');

  await clearAndType(view, page, 'select * from users u where u.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('id');
  await expect(tooltip).toContainText('name');
  await page.keyboard.press('Escape');

  expect(consoleErrors).toEqual([]);
});

// Table names come from the tree's cache (consoleRelationNames) even with no DDL document.
test('with no DDL document, table names and columns complete from the cache (D4/D5/D14)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-3';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    appSchemaColumnsSnapshot(CONNECTION_ID),
    // No schemaGet override: mockRuntime's WILDCARD_DEFAULTS answers with an empty document, the state of a brand-new connection.
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  // Expanding the console's container populates treeState.children, as opening it in the project tree would.
  await expandRow(page, APP_PATH);
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const tooltip = page.locator('.suggest-widget.visible');
  await typeInto(view, page, 'select * from ');
  await page.keyboard.press('Control+Space');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('order_items');
  await expect(tooltip).toContainText('customers');
  await page.keyboard.press('Escape');

  await clearAndType(view, page, 'sel');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('SELECT');
  await page.keyboard.press('Escape');

  // Column completion works from the cache: order_items' columns with their declared type in the detail, as a DDL document would offer.
  await clearAndType(view, page, 'select * from order_items oi where oi.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('quantity');
  await expect(tooltip).toContainText('integer');
  await page.keyboard.press('Escape');

  // One treeSchemaColumns call for the console's container, not one per keystroke: the language layer never fetches on its own.
  const schemaColumnsCalls = control
    .log()
    .filter((e) => e.channel === IPC.treeSchemaColumns).length;
  await typeInto(view, page, ' and oi.quantity > 1');
  expect(control.log().filter((e) => e.channel === IPC.treeSchemaColumns).length).toBe(
    schemaColumnsCalls,
  );

  expect(consoleErrors).toEqual([]);
});

test('a console opened at the connection root still completes table names from whatever the tree already has loaded (P4)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-root';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'amber');
  // Loads order_items/customers into treeState.children for APP_PATH, which a root console's relation-names union reads.
  await expandRow(page, APP_PATH);

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const tooltip = page.locator('.suggest-widget.visible');
  await typeInto(view, page, 'select * from ');
  await page.keyboard.press('Control+Space');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('order_items');
  await expect(tooltip).toContainText('customers');
  await page.keyboard.press('Escape');

  await clearAndType(view, page, 'sel');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('SELECT');
  await page.keyboard.press('Escape');

  expect(consoleErrors).toEqual([]);
});

test('a console opened at the connection root with nothing expanded offers no completion at all (P4)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-root-cold';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'cyan');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'cyan'),
      response: CONNECTION_SUMMARY,
    },
    // connectPostgresOnly needs the connect response; the treeChildren snapshots this also provides are never consumed.
    ...connectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectPostgresOnly(page, 'Schema DB', 'cyan');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const tooltip = page.locator('.suggest-widget.visible');
  await clearAndType(view, page, 'sel');
  await page.waitForTimeout(300); // no debounce to wait out — this is asserting an absence
  await expect(tooltip).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

test('hovering a column the cache knows about, that the user never opened, shows its type (D6)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-cache-hover';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    appSchemaColumnsSnapshot(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select quantity from order_items');
  await hoverWord(page, view, 'quantity');
  const hover = page.locator('.monaco-hover:not(.hidden)');
  await expect(hover).toBeVisible({ timeout: 5_000 });
  await expect(hover).toContainText('integer');

  await expect(view.locator('.squiggly-warning')).toHaveCount(0, { timeout: 3_000 });
});

test('a DDL document still wins over the cache (D4)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-sql-schema-doc-wins';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const DOC_ONLY_DDL = `CREATE TABLE widgets (
  id integer PRIMARY KEY,
  label text NOT NULL
);`;
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    appSchemaColumnsSnapshot(CONNECTION_ID),
    {
      channel: IPC.schemaGet,
      args: { connectionId: CONNECTION_ID },
      response: {
        connectionId: CONNECTION_ID,
        ddl: DOC_ONLY_DDL,
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const tooltip = page.locator('.suggest-widget.visible');
  // widgets (the document's table, not in the cache's order_items) completes: the document, not the cache, drives completion.
  await typeInto(view, page, 'select * from ');
  await page.keyboard.press('Control+Space');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('widgets');
  await page.keyboard.press('Escape');

  await clearAndType(view, page, 'select * from widgets w where w.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('label');
  await page.keyboard.press('Escape');

  expect(consoleErrors).toEqual([]);
});

test('a diagnostic fires only for what the DDL cannot prove (D7)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-4';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    {
      channel: IPC.schemaGet,
      args: { connectionId: CONNECTION_ID },
      response: {
        connectionId: CONNECTION_ID,
        ddl: TWO_TABLE_DDL,
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select * from oredrs');
  await expect(view.locator('.squiggly-warning')).toHaveCount(1, { timeout: 5_000 });

  await clearAndType(view, page, 'select * from users u join orders o on o.user_id = u.id');
  await expect(view.locator('.squiggly-warning')).toHaveCount(0, { timeout: 5_000 });

  expect(consoleErrors).toEqual([]);
});

test('hovering a known column shows its verbatim declared type (D8)', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-sql-schema-5';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    {
      channel: IPC.schemaGet,
      args: { connectionId: CONNECTION_ID },
      response: {
        connectionId: CONNECTION_ID,
        ddl: TWO_TABLE_DDL,
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select total from orders');
  await hoverWord(page, view, 'total');
  const hover = page.locator('.monaco-hover:not(.hidden)');
  await expect(hover).toBeVisible({ timeout: 5_000 });
  await expect(hover).toContainText('numeric(10,2)');
});

test('the "Fill from connection" button and the no-schema hint are gone (D7)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-sql-schema-no-fill';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Schema DB', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Schema DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...orderItemsFixture(CONNECTION_ID).control,
    // No schemaGet/treeSchemaColumns override: an empty document and cache, the state of a brand-new connection.
    {
      channel: IPC.schemaSet,
      args: { connectionId: CONNECTION_ID, ddl: 'CREATE TABLE t (id integer PRIMARY KEY);' },
      response: {
        connectionId: CONNECTION_ID,
        ddl: 'CREATE TABLE t (id integer PRIMARY KEY);',
        updatedAt: '2026-01-01T00:00:00.000Z',
      },
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectAndExpandPostgres(page, 'Schema DB', 'green');
  await openConsoleFromMenu(page, APP_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();
  await expect(view.locator('[data-testid="console-no-schema-hint"]')).toHaveCount(0);
  await expect(view.locator('[data-testid="console-no-schema-hint-setup"]')).toHaveCount(0);
  await expect(view.locator('[data-testid="console-no-schema-hint-dismiss"]')).toHaveCount(0);

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-schema"]');
  const dialog = page.locator('[data-testid="schema-dialog"]');
  await expect(dialog).toBeVisible();
  await expect(page.locator('[data-testid="schema-fill-from-connection"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="schema-fill-cancel"]')).toHaveCount(0);

  await dialog.locator('.view-lines').click();
  await page.keyboard.type('CREATE TABLE t (id integer PRIMARY KEY);');
  await page.locator('[data-slot="dialog-footer"] button', { hasText: /^Save$/ }).click();
  await expect(dialog).toHaveCount(0);
});
