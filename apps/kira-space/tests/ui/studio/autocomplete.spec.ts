import { DATA_OP } from '@shared/protocol/dataOps';
import { onWeb } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, part, settle, style, studioTest as test, type UiPage, webEval } from '../fixtures';
import { expectLit } from '../support/twoDrivers';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import {
  connectFirst,
  connectMongo,
  connectRedis,
  createConnection,
  openConsoleFromMenu,
} from './support/connect';
import { mongoCreateArgs, newConnectionControl, redisCreateArgs } from './support/connectionArgs';
import { hoverWord } from './support/editor';
import { editorText } from './support/editorText';
import {
  DB_PATH as MARIADB_DB_PATH,
  connectAndExpandControl as mariadbConnectAndExpandControl,
  mariadbConnectionSummary,
  orderItemsFixture,
} from './support/mariadbFixture';
import {
  DB_PATH as MONGO_DB_PATH,
  connectAndExpandControl as mongoConnectAndExpandControl,
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from './support/mongoFixture';
import {
  connectControl as redisConnectControl,
  redisConnectionSummary,
} from './support/redisFixture';
import { expandRow, findRow, openRowMenu } from './support/tree';
import { expectSuggestionFocused } from './support/webOnly';

// MariaDB, MongoDB and Redis fixtures come from real containers;
// 'orange' is not in `CONNECTION_COLOR_CHOICES`, so connections use 'amber'.

test.describe.configure({ timeout: 60_000 });

function mariadbCreateArgs(name: string) {
  return {
    name,
    kind: 'mariadb',
    color: 'amber',
    mode: 'fields',
    readOnly: false,
    host: '127.0.0.1',
    port: 3306,
    database: 'kira_test',
    username: 'kira',
    password: null,
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
  };
}

async function connectMariadb(
  page: UiPage,
  name: string,
  _color: string,
  opts: { expand?: boolean } = {},
): Promise<void> {
  await createConnection(page, 'mariadb', name);

  await connectFirst(page);
  if (opts.expand ?? true) {
    await expandRow(page, '');
    await expandRow(page, MARIADB_DB_PATH);
  }
}

test('autocomplete — SQL filter row (WHERE)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mariadb-1';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMariadb(page, 'MariaDB', 'amber');
  await (await findRow(page, `${MARIADB_DB_PATH}/table:order_items`)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({ timeout: 15_000 });

  const whereInput = page.locator('[data-testid="filter-where-input"]');
  await whereInput.click();
  await whereInput.pressSequentially('quan');
  const suggestions = page.locator(part('completion-list')).getByRole('option');
  await expect(suggestions.filter({ hasText: 'quantity' })).toBeVisible({ timeout: 5_000 });

  await page.keyboard.press('Tab');
  await expect(whereInput).toHaveValue('quantity');
  await expect(suggestions).toHaveCount(0);

  await whereInput.fill('quantity > 1');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(2, { timeout: 10_000 });

  await whereInput.fill('');
  await page.keyboard.press('Enter');

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — Mongo filter row', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mongo-1';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  const view = page.locator('[data-testid="document-view"]');
  await expect(view).toBeVisible();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  const filterInput = page.locator('[data-testid="document-search"]');
  await filterInput.click();
  await filterInput.pressSequentially('nam');
  const suggestions = page.locator(part('completion-list')).getByRole('option');
  await expect(suggestions.filter({ hasText: 'name' })).toBeVisible({ timeout: 5_000 });

  await page.keyboard.press('Tab');
  await expect(filterInput).toHaveValue('name: ');

  await filterInput.fill("{ name: 'widget-1' }");
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="document-row"]')).toHaveCount(1, { timeout: 10_000 });

  await filterInput.fill('');
  await page.keyboard.press('Enter');

  expect(consoleErrors).toEqual([]);
});

function readOpsCount(ops: { op: string }[], op: string): number {
  return ops.filter((o) => o.op === op).length;
}

async function openWidgetsFilter(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const CONNECTION_ID = 'conn-ac-mongo-noop';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const APPLIED_FILTER = "{ name: 'widget-1' }";
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    {
      op: DATA_OP.count,
      payload: {
        connectionId: CONNECTION_ID,
        path: WIDGETS_PATH,
        filter: APPLIED_FILTER,
        refresh: false,
      },
      response: { kind: 'count', value: 1, exact: true, stale: false, source: 'server' },
    },
  ];
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  const filterInput = page.locator('[data-testid="document-search"]');
  // AutocompleteField's prefix label is a sibling of the input, not a descendant; `data-testid`
  // lands on the input via `$attrs`.
  const filterLabel = page
    .locator(`${part('field-box')}:has([data-testid="document-search"]) ${part('filter-label')}`)
    .filter({ hasText: 'FILTER' });
  await expect(filterLabel).toHaveText('FILTER');
  return { page, stream, filterInput, filterLabel, APPLIED_FILTER };
}

test('Mongo filter row — an idle blur is a no-op, Escape reverts', async ({
  relaunch,
  consoleErrors,
}) => {
  const { page, stream, filterInput, APPLIED_FILTER } = await openWidgetsFilter(relaunch);

  await filterInput.fill(APPLIED_FILTER);
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="document-row"]')).toHaveCount(1, { timeout: 10_000 });

  await filterInput.click();
  await page.click('[data-testid="document-count"]');
  await expect(page.locator('[data-testid="document-pager"]')).toContainText('of 1', {
    timeout: 10_000,
  });

  // An idle blur must not repage the collection, discard the exact count, or issue a second
  // read/count round trip.
  const opsBeforeBlur = await stream.ops();
  await filterInput.click();
  // The view title takes no focus and starts nothing.
  await page.locator('[data-testid="document-target"]').click();
  await expect(filterInput).not.toBeFocused();
  await expect.poll(async () => (await stream.ops()).length).toBe(opsBeforeBlur.length);
  expect(readOpsCount(await stream.ops(), DATA_OP.read)).toBe(
    readOpsCount(opsBeforeBlur, DATA_OP.read),
  );
  expect(readOpsCount(await stream.ops(), DATA_OP.count)).toBe(1);
  await expect(page.locator('[data-testid="document-pager"]')).toContainText('of 1');

  await filterInput.click();
  await filterInput.fill('{ bogus: 1 }');
  await page.keyboard.press('Escape');
  await expect(filterInput).toHaveValue(APPLIED_FILTER);
  expect(readOpsCount(await stream.ops(), DATA_OP.read)).toBe(
    readOpsCount(opsBeforeBlur, DATA_OP.read),
  );

  expect(consoleErrors).toEqual([]);
});

test('Mongo filter row — the FILTER label lights up once a filter applies', async ({
  relaunch,
}) => {
  const { page, filterInput, filterLabel, APPLIED_FILTER } = await openWidgetsFilter(relaunch);
  await expectLit(filterLabel, false);

  await filterInput.fill(APPLIED_FILTER);
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="document-row"]')).toHaveCount(1, { timeout: 10_000 });
  await expectLit(filterLabel, true);

  await filterInput.click();
  await filterInput.blur();
  await expectLit(filterLabel, true);
});

test('Mongo document row — Copy document / Copy as JSON / Copy _id', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-copy';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-view"]')).toBeVisible();
  const firstRow = page.locator('[data-testid="document-row"]').first();
  await expect(firstRow).toBeVisible({ timeout: 15_000 });

  await installClipboardSpy(page);

  // Copy document is a named-format submenu: open it as interaction.spec.ts's openSubmenu does.
  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-document"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  const copiedDoc = await lastClipboardWrite(page);
  expect(copiedDoc).toContain('ObjectId("000000000000000000000000")');
  expect(copiedDoc).toContain('"name": "widget-0"');

  // "Plain JSON" strips every $-prefixed wrapper: the ObjectId becomes a bare hex string.
  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-plain-json"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  const copiedPlain = await lastClipboardWrite(page);
  expect(copiedPlain).not.toContain('$oid');
  expect(JSON.parse(copiedPlain)).toMatchObject({
    _id: '000000000000000000000000',
    name: 'widget-0',
  });

  // Same "Canonical Extended JSON" item as the console's document result (console/menu.ts), not the
  // shell form above.
  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-as-json"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  const copiedJson = await lastClipboardWrite(page);
  expect(copiedJson).toContain('"$oid": "000000000000000000000000"');
  expect(copiedJson).toContain('"name": "widget-0"');
  expect(copiedJson).not.toContain('ObjectId(');

  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-relaxed-json"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  const copiedRelaxed = await lastClipboardWrite(page);
  expect(copiedRelaxed).toContain('"$oid": "000000000000000000000000"');
  expect(copiedRelaxed).toContain('"name": "widget-0"');

  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-id"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  expect(await lastClipboardWrite(page)).toBe('ObjectId("000000000000000000000000")');

  expect(consoleErrors).toEqual([]);
});

test('Mongo document row — Copy document surfaces a rejected clipboard write', {
  tag: '@web',
}, async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mongo-copy-fail';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-view"]')).toBeVisible();
  const firstRow = page.locator('[data-testid="document-row"]').first();
  await expect(firstRow).toBeVisible({ timeout: 15_000 });

  await webEval(page, () => {
    navigator.clipboard.writeText = () => Promise.reject(new Error('NotAllowedError: denied'));
  });

  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-document"]');

  await expect(page.locator('[data-testid="document-action-error"]')).toBeVisible();
  await expect(page.locator('[data-testid="document-action-error"]')).toContainText(
    'NotAllowedError',
  );

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — console shows SQL keywords on a resolved dialect (MariaDB)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mariadb-2';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY),
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('SEL');
  await expect(page.locator(part('suggest-widget')).filter({ visible: true })).toBeVisible({
    timeout: 5_000,
  });
  await expect(page.locator(part('suggest-widget')).filter({ visible: true })).toContainText(
    'SELECT',
  );
  await page.keyboard.press('Escape');
  await expect(page.locator(part('suggest-widget')).filter({ visible: true })).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

async function openPlainPopup(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const CONNECTION_ID = 'conn-ac-mariadb-3';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMariadb(page, 'MariaDB', 'amber');
  await (await findRow(page, `${MARIADB_DB_PATH}/table:order_items`)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({ timeout: 15_000 });

  const whereInput = page.locator('[data-testid="filter-where-input"]');
  await whereInput.click();
  await whereInput.pressSequentially('quan');
  const plainPopup = page.locator(part('completion-list'));
  await expect(plainPopup).toBeVisible({ timeout: 5_000 });
  return { page, plainPopup };
}

async function openConsolePopup(page: UiPage) {
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('SEL');
  const suggestWidget = page.locator(part('suggest-widget')).filter({ visible: true });
  await expect(suggestWidget).toBeVisible({ timeout: 5_000 });
  return suggestWidget;
}

test('autocomplete — the plain-field popup and the console popup both render (D8)', async ({
  relaunch,
  consoleErrors,
}) => {
  const { page } = await openPlainPopup(relaunch);
  await openConsolePopup(page);
  expect(consoleErrors).toEqual([]);
});

test('autocomplete — both popups use the same data font (D8)', async ({ relaunch }) => {
  const { page, plainPopup } = await openPlainPopup(relaunch);
  const plainRowFont = await style(plainPopup.getByRole('option').first(), 'font-family');
  const suggestWidget = await openConsolePopup(page);
  // Each suggestion row's `.main` div carries the data font inline from MonacoHost's `fontFamily`,
  // unlike the widget chrome.
  // GPUI draws a row's text straight in the row.
  const row = suggestWidget.locator(part('editor-list-row'));
  let main = row;
  await onWeb(page, async () => {
    main = suggestWidget.locator(`${part('editor-list-row')} ${part('suggest-row-main')}`);
  });
  const suggestRowFont = await style(main.first(), 'font-family');
  expect(suggestRowFont.startsWith(plainRowFont)).toBe(true);
});

// Prec.highest on the completion keymap keeps CodeMirror's defaultKeymap from shadowing
// ArrowUp/ArrowDown.
test('autocomplete — arrow keys navigate the completion popup, Tab still accepts, Enter still newlines (P31 D36/D37)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mariadb-3';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY),
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('SEL');
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });
  await expect(tooltip).toBeVisible({ timeout: 5_000 });

  // Monaco's suggest widget marks the highlighted `div.monaco-list-row[role="option"]` with
  // `focused` plus the listbox's `aria-activedescendant`, not `aria-selected`.
  const options = tooltip.locator(`${part('editor-list-row')}[role="option"]`);
  await expectSuggestionFocused(page, options.first());
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  const thirdText = await options.nth(2).innerText();
  await expectSuggestionFocused(page, options.nth(2));
  await expectSuggestionFocused(page, options.first(), false);

  await page.keyboard.press('Tab');
  await expect(tooltip).toHaveCount(0);
  await expect.poll(() => editorText(sqlConsole)).toContain(thirdText);

  await page.keyboard.type(' SEL');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  const beforeEnterLines = await sqlConsole.locator(part('editor-line')).count();
  await page.keyboard.press('Enter');
  await expect(sqlConsole.locator(part('editor-line'))).toHaveCount(beforeEnterLines + 1);

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — Mongo console completes collections, methods and operators', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-2';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });

  // The console gets its own `mongo` mode, not `language="sql"`: `find` is not a SQL keyword, and
  // completion offers only what mongo/console.ts accepts.
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });

  await mongoConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('widgets');
  // Unfiltered collections sort alphabetically, so Tab would accept the first, not "widgets": click
  // the exact option.
  await tooltip.getByText('widgets', { exact: true }).click();
  await expect(mongoConsole.locator(part('editor-lines'))).toContainText('db.widgets');

  await page.keyboard.type('.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('find');
  await expect(tooltip).toContainText('aggregate');
  await tooltip.getByText('find', { exact: true }).click();
  await expect(mongoConsole.locator(part('editor-lines'))).toContainText('db.widgets.find');

  // Position 3: a `$`-prefixed token offers the query-operator vocabulary and no SQL keyword.
  await page.keyboard.type('({ name: $');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('$eq');
  await expect(tooltip).not.toContainText('SELECT');
  await page.keyboard.press('Escape');
  await expect(tooltip).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — Mongo console degrades to methods/operators when the database was never expanded', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-3';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  // The database node is never expanded: no `treeState.children` entry, so collection-name
  // completion has nothing.
  await connectMongo(page, 'Mongo', 'green', { expand: false });
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });

  await mongoConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.');
  await settle(page, 'a database never expanded must open no completion popup', 300);
  await expect(tooltip).toHaveCount(0);

  await page.keyboard.type('widgets.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('find');

  expect(consoleErrors).toEqual([]);
});

// Mongo has no field-level schema: the console samples documents the collection's view has loaded,
// keyed by (connectionId, database, collection).
test("autocomplete — Mongo console offers a loaded collection's own field names inside a filter literal (D8)", async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-fields';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });

  await (await findRow(page, WIDGETS_PATH)).dblclick();
  const docView = page.locator('[data-testid="document-view"]');
  await expect(docView).toBeVisible();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });

  await mongoConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.widgets.find({n');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('name');
  // The BSON constructors are still offered, merged not replaced; the fuzzy filter narrows a bare
  // "n" to Number* constructors.
  await expect(tooltip).toContainText('NumberLong');
  await page.keyboard.press('Escape');

  // A collection nobody has browsed offers only the constructors.
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await page.keyboard.type('db.big_widgets.find({n');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).not.toContainText('name');
  await expect(tooltip).toContainText('NumberLong');
  await page.keyboard.press('Escape');

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — Redis console completes command names on the first token only', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-redis-1';
  const CONNECTION_SUMMARY = redisConnectionSummary(CONNECTION_ID, 'Redis', 'red');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(redisCreateArgs('Redis'), CONNECTION_SUMMARY),
    ...redisConnectControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectRedis(page, 'Redis', 'red');

  // Completion is restricted to the first token of a statement, never a key or value.
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const redisConsole = page.locator('[data-testid="console-view"]');
  await expect(redisConsole).toBeVisible();
  const tooltip = page.locator(part('suggest-widget')).filter({ visible: true });

  await redisConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('GE');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('GET key');
  await page.keyboard.press('Tab');
  await expect(redisConsole.locator(part('editor-lines'))).toContainText('GET');

  await page.keyboard.type(' somek');
  await settle(page, 'a Redis key token must open no completion popup', 300);
  await expect(tooltip).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

test('console lint — SQL diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mariadb-4';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mariadbCreateArgs('MariaDB'), CONNECTION_SUMMARY),
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const stringConsole = page.locator('[data-testid="console-view"]');
  await expect(stringConsole).toBeVisible();
  await stringConsole.locator(part('editor-lines')).click();

  await page.keyboard.type('SELECT 1;');
  await expect(stringConsole.locator(part('editor-squiggly-error'))).toHaveCount(0, {
    timeout: 5_000,
  });

  await page.keyboard.type(" SELECT '");
  await expect(stringConsole.locator(part('editor-squiggly-error'))).toHaveCount(1, {
    timeout: 5_000,
  });

  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const parenConsole = page.locator('[data-testid="console-view"]');
  await expect(parenConsole).toBeVisible();
  await parenConsole.locator(part('editor-lines')).click();

  await page.keyboard.type('SELECT (1;');
  await expect(parenConsole.locator(part('editor-squiggly-error'))).toHaveCount(1, {
    timeout: 5_000,
  });

  expect(consoleErrors).toEqual([]);
});

test('console lint — Mongo diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mongo-4';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(mongoCreateArgs('Mongo'), CONNECTION_SUMMARY),
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  await mongoConsole.locator(part('editor-lines')).click();

  await page.keyboard.type('db.widgets.find()');
  await expect(mongoConsole.locator(part('editor-squiggly-error'))).toHaveCount(0, {
    timeout: 5_000,
  });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const methodConsole = page.locator('[data-testid="console-view"]');
  await expect(methodConsole).toBeVisible();
  await methodConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.widgets.upsert({})');
  await settle(page, 'Mongo lint is debounced: the diagnostic must be final before the hover', 500);

  const underline = methodConsole.locator(part('editor-squiggly-error'));
  await expect(underline).toHaveCount(1, { timeout: 5_000 });
  await hoverWord(page, methodConsole, 'upsert');
  const markerHover = page.locator(part('editor-hover')).filter({ visible: true });
  await expect(markerHover).toBeVisible({ timeout: 5_000 });
  await expect(markerHover).toContainText('upsert');
  await page.mouse.move(0, 0);

  // The argument is validated against the app's Mongo shell-literal grammar, not JSON.parse (which
  // would reject valid shell input).
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const brokenArgConsole = page.locator('[data-testid="console-view"]');
  await expect(brokenArgConsole).toBeVisible();
  await brokenArgConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.widgets.find({a:})');
  await expect(brokenArgConsole.locator(part('editor-squiggly-error'))).toHaveCount(1, {
    timeout: 5_000,
  });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const shellLiteralConsole = page.locator('[data-testid="console-view"]');
  await expect(shellLiteralConsole).toBeVisible();
  await shellLiteralConsole.locator(part('editor-lines')).click();
  await page.keyboard.type('db.widgets.find({_id: ObjectId("507f191e810c19729de860ea")})');
  await expect(shellLiteralConsole.locator(part('editor-squiggly-error'))).toHaveCount(0, {
    timeout: 5_000,
  });

  expect(consoleErrors).toEqual([]);
});

test('console lint — Redis diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-redis-2';
  const CONNECTION_SUMMARY = redisConnectionSummary(CONNECTION_ID, 'Redis', 'red');
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(redisCreateArgs('Redis'), CONNECTION_SUMMARY),
    ...redisConnectControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectRedis(page, 'Redis', 'red');

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const stringConsole = page.locator('[data-testid="console-view"]');
  await expect(stringConsole).toBeVisible();
  await stringConsole.locator(part('editor-lines')).click();

  await page.keyboard.type('GET somekey');
  await expect(stringConsole.locator(part('editor-squiggly-error'))).toHaveCount(0, {
    timeout: 5_000,
  });

  await page.keyboard.type(" SET k '");
  await expect(stringConsole.locator(part('editor-squiggly-error'))).toHaveCount(1, {
    timeout: 5_000,
  });

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const multilineConsole = page.locator('[data-testid="console-view"]');
  await expect(multilineConsole).toBeVisible();
  await multilineConsole.locator(part('editor-lines')).click();

  await page.keyboard.type('GET a\nGET b');
  await expect(multilineConsole.locator(part('editor-squiggly-warning'))).toHaveCount(2, {
    timeout: 5_000,
  });

  expect(consoleErrors).toEqual([]);
});
