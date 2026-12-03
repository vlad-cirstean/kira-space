import type { Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import {
  connectMongo,
  connectRedis,
  createConnection,
  openConsoleFromMenu,
} from './support/connect';
import { mongoCreateArgs, redisCreateArgs } from './support/connectionArgs';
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
import { connectionRow, expandRow, findRow, openRowMenu } from './support/tree';

// Three non-Postgres adapters (MariaDB, MongoDB, Redis) captured from real containers. Every scenario drives real
// DOM/keyboard behaviour; the feature under test (Enter still means "run/apply" with the completion popup open) is
// renderer-side, so containers are needed only at fixture-capture time.
//
// Fixture provenance (never hand-write a captured response):
//   - MariaDB: tests/ui/support/mariadbFixture.ts, `scripts/capture-tree.ts mariadb` against a container seeded with
//     packages/db-fixtures/fixtures/0002_mariadb_seed.sql.
//   - MongoDB: tests/ui/support/mongoFixture.ts, `scripts/capture-tree.ts mongo` against Mongo 7 seeded with
//     packages/db-fixtures/fixtures/0003_mongo_seed.ts.
//   - Redis: tests/ui/support/redisFixture.ts, a captured `connect()` response only (every Redis scenario here is
//     client-side completion/lint vocabulary, no data-plane round trip).
// scripts/capture-tree.ts generalizes capture-postgres-tree.ts to any packages/db-fixtures/support/<adapter>.ts fixture.
//
// Postgres's `forListeningPorts()` wait strategy hangs under `bun run`'s testcontainers in this sandbox (CLAUDE.md Docker
// section); MariaDB (`Wait.forHealthCheck()`), Mongo (`Wait.forLogMessage()`) and Redis (default) do not combine with it.
//
// Connections are created through the add-connection dialog. 'orange' (the original MariaDB fixture's colour) is not in
// ConnectionDialog's `CONNECTION_COLOR_CHOICES` (valid only as a stored value), so 'amber', the nearest offered hue, is used.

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
  page: Page,
  name: string,
  _color: string,
  opts: { expand?: boolean } = {},
): Promise<void> {
  await createConnection(page, 'mariadb', name);

  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mariadbCreateArgs('MariaDB'),
      response: CONNECTION_SUMMARY,
    },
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
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'quantity' })).toBeVisible({ timeout: 5_000 });

  // Tab accepts the top match without running the query — the grid must not have refetched yet.
  await page.keyboard.press('Tab');
  await expect(whereInput).toHaveValue('quantity');
  await expect(suggestions).toHaveCount(0);

  // Finishing the filter by hand and pressing Enter still applies it (data-view.spec.ts's fill()+press('Enter') pattern).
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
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
  const suggestions = page.locator('.autocomplete-suggestions li');
  await expect(suggestions.filter({ hasText: 'name' })).toBeVisible({ timeout: 5_000 });

  // A bare field name accepts as "name: "; the box's JSON5-lite grammar takes over, as when typed by hand.
  await page.keyboard.press('Tab');
  await expect(filterInput).toHaveValue('name: ');

  // fill()+press('Enter') on a complete filter still applies it untouched.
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

// The FILTER label lights up like SORT, an idle blur is a no-op (no repage, exact-count reset or reload), and Escape
// reverts an unsent edit.
test('Mongo filter row — the FILTER label lights up, an idle blur is a no-op, Escape reverts', async ({
  relaunch,
  consoleErrors,
}) => {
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  const filterInput = page.locator('[data-testid="document-search"]');
  // AutocompleteField's prefix label is a sibling of the real <input> (both under one .p-input box), not a descendant;
  // data-testid lands on the input via $attrs. The box is a <fieldset> (InputGroup), selected structurally (the span with
  // this literal text).
  const filterLabel = page
    .locator('.p-input:has([data-testid="document-search"]) span')
    .filter({ hasText: 'FILTER' });
  await expect(filterLabel).toHaveText('FILTER');
  await expect(filterLabel).not.toHaveClass(/text-state-on/);

  await filterInput.fill(APPLIED_FILTER);
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="document-row"]')).toHaveCount(1, { timeout: 10_000 });
  await expect(filterLabel).toHaveClass(/text-state-on/);

  await filterInput.click();
  await page.click('[data-testid="document-count"]');
  await expect(page.locator('[data-testid="document-pager"]')).toContainText('of 1', {
    timeout: 10_000,
  });

  // An idle blur (focus in, focus straight out, nothing typed) must not repage the collection,
  // throw away the exact count just run, or issue a second read/count round trip.
  const opsBeforeBlur = await stream.ops();
  await filterInput.click();
  await filterInput.evaluate((el) => (el as HTMLElement).blur());
  await expect.poll(async () => (await stream.ops()).length).toBe(opsBeforeBlur.length);
  expect(readOpsCount(await stream.ops(), DATA_OP.read)).toBe(
    readOpsCount(opsBeforeBlur, DATA_OP.read),
  );
  expect(readOpsCount(await stream.ops(), DATA_OP.count)).toBe(1);
  await expect(page.locator('[data-testid="document-pager"]')).toContainText('of 1');
  await expect(filterLabel).toHaveClass(/text-state-on/);

  // Escape reverts an unsent edit rather than applying it.
  await filterInput.click();
  await filterInput.fill('{ bogus: 1 }');
  await page.keyboard.press('Escape');
  await expect(filterInput).toHaveValue(APPLIED_FILTER);
  expect(readOpsCount(await stream.ops(), DATA_OP.read)).toBe(
    readOpsCount(opsBeforeBlur, DATA_OP.read),
  );

  expect(consoleErrors).toEqual([]);
});

// These "Copy document" cases live here because this file owns the connectMongo/mongoCreateArgs helpers; no documents-only
// UI spec exists to share them.
//
// Clipboard spy as in data-view.spec.ts's installClipboardSpy: WebKit has no clipboard-permission grant, so spying on
// writeText proves what landed without an OS clipboard.
test('Mongo document row — Copy document / Copy as JSON / Copy _id', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-copy';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-view"]')).toBeVisible();
  const firstRow = page.locator('[data-testid="document-row"]').first();
  await expect(firstRow).toBeVisible({ timeout: 15_000 });

  await installClipboardSpy(page);

  // Copy document is a named-format submenu (Shell mode / Canonical Extended JSON / Relaxed Extended JSON): open it as
  // interaction.spec.ts's openSubmenu does (hover the parent, wait for the panel).
  await firstRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-document"]');
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);
  const copiedDoc = await lastClipboardWrite(page);
  expect(copiedDoc).toContain('ObjectId("000000000000000000000000")');
  expect(copiedDoc).toContain('"name": "widget-0"');

  // The listed-first "Plain JSON" format strips every $-prefixed wrapper: the ObjectId becomes a bare hex string, not
  // `{"$oid": ...}`.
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

  // The same "Canonical Extended JSON" item as the console's document result (console/menu.ts): the canonical body, not
  // the shell form above.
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

  // Relaxed Extended JSON keeps $oid wrapped (no relaxed ObjectId variant) but is otherwise the same document.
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

// A rejected navigator.clipboard.writeText (denied permission, unfocused window; real on macOS, docs/ARCHITECTURE.md
// "WebKit's clipboard gesture heuristics") must surface an error: ContextMenu's `onItemClick` is never awaited by its
// `@click`, so a copy item without its own catch fails silently. documents/menu.ts's copyOrReportError mirrors the
// delete-document handler's try/catch + setActionError.
test('Mongo document row — Copy document surfaces a rejected clipboard write', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-copy-fail';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await (await findRow(page, `${MONGO_DB_PATH}/collection:widgets`)).dblclick();
  await expect(page.locator('[data-testid="document-view"]')).toBeVisible();
  const firstRow = page.locator('[data-testid="document-row"]').first();
  await expect(firstRow).toBeVisible({ timeout: 15_000 });

  await page.evaluate(() => {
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mariadbCreateArgs('MariaDB'),
      response: CONNECTION_SUMMARY,
    },
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator('.view-lines').click();
  await page.keyboard.type('SEL');
  await expect(page.locator('.suggest-widget.visible')).toBeVisible({ timeout: 5_000 });
  await expect(page.locator('.suggest-widget.visible')).toContainText('SELECT');
  await page.keyboard.press('Escape');
  await expect(page.locator('.suggest-widget.visible')).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

// Monaco's suggest widget is a VS Code component with its own packaged stylesheet, which is absent from
// `document.styleSheets` where the widget renders here: no rule sets a background, so `getComputedStyle` reads
// transparent despite `editorSuggestWidget.background` in `editor/monacoTheme.ts` (wired to the custom property, present
// up to the widget's reparented location in `overflowWidgetsContainer()`). Cosmetic only: the widget is interactive and
// the dark chrome hides the gap. What can be asserted: both popups exist, are visible and share the font (from each
// element's explicit `font-family`, not Monaco's stylesheet).
test('autocomplete — the plain-field popup and the console popup both render, in the same data font (D8)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mariadb-3';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mariadbCreateArgs('MariaDB'),
      response: CONNECTION_SUMMARY,
    },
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
  const plainPopup = page.locator('.autocomplete-suggestions');
  await expect(plainPopup).toBeVisible({ timeout: 5_000 });
  const plainRowFont = await plainPopup
    .locator('li')
    .first()
    .evaluate((el) => getComputedStyle(el).fontFamily);

  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator('.view-lines').click();
  await page.keyboard.type('SEL');
  const suggestWidget = page.locator('.suggest-widget.visible');
  await expect(suggestWidget).toBeVisible({ timeout: 5_000 });
  // Each suggestion row's `.main` div (Monaco's inner label) carries the data font as an explicit inline style from
  // MonacoHost's `fontFamily` option, unlike the widget's chrome (see header). Monaco appends a generic fallback stack, so
  // check the primary font, not the full computed string.
  const suggestRowFont = await suggestWidget
    .locator('.monaco-list-row .main')
    .first()
    .evaluate((el) => getComputedStyle(el).fontFamily);
  expect(suggestRowFont.startsWith(plainRowFont)).toBe(true);

  expect(consoleErrors).toEqual([]);
});

// ArrowUp/ArrowDown must reach the completion popup: Prec.highest on the completion keymap keeps CodeMirror's
// defaultKeymap from shadowing them, independent of array order.
test('autocomplete — arrow keys navigate the completion popup, Tab still accepts, Enter still newlines (P31 D36/D37)', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mariadb-3';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mariadbCreateArgs('MariaDB'),
      response: CONNECTION_SUMMARY,
    },
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const sqlConsole = page.locator('[data-testid="console-view"]');
  await expect(sqlConsole).toBeVisible();
  await sqlConsole.locator('.view-lines').click();
  await page.keyboard.type('SEL');
  const tooltip = page.locator('.suggest-widget.visible');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });

  // Monaco's suggest widget renders rows as `div.monaco-list-row[role="option"]` (not `<li>`) and marks the highlighted
  // one with a `focused` class plus the `listbox`'s `aria-activedescendant`, not a per-row `aria-selected`.
  const options = tooltip.locator('.monaco-list-row[role="option"]');
  await expect(options.first()).toHaveClass(/focused/);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  const thirdText = await options.nth(2).innerText();
  await expect(options.nth(2)).toHaveClass(/focused/);
  await expect(options.first()).not.toHaveClass(/focused/);

  await page.keyboard.press('Tab');
  await expect(tooltip).toHaveCount(0);
  await expect.poll(() => editorText(sqlConsole)).toContain(thirdText);

  // Enter still inserts a newline while a fresh popup is open.
  await page.keyboard.type(' SEL');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  const beforeEnterLines = await sqlConsole.locator('.view-line').count();
  await page.keyboard.press('Enter');
  await expect(sqlConsole.locator('.view-line')).toHaveCount(beforeEnterLines + 1);

  expect(consoleErrors).toEqual([]);
});

test('autocomplete — Mongo console completes collections, methods and operators', async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-2';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });

  // The console gets its own `mongo` mode (not `language="sql"`): `find` is not coloured as a SQL keyword and completion
  // offers only what mongo/console.ts's grammar accepts.
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator('.suggest-widget.visible');

  // Position 1: after `db.`, collection names (read from the tree's cache, no round trip).
  await mongoConsole.locator('.view-lines').click();
  await page.keyboard.type('db.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('widgets');
  // Unfiltered collections sort alphabetically (big_widgets, empty_collection, oversized_widgets, validated_widgets,
  // widgets), so Tab would accept the first, not "widgets": click the exact option.
  await tooltip.getByText('widgets', { exact: true }).click();
  await expect(mongoConsole.locator('.view-lines')).toContainText('db.widgets');

  // Position 2: after `db.<collection>.`, the ten supported methods.
  await page.keyboard.type('.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('find');
  await expect(tooltip).toContainText('aggregate');
  // Methods sort alphabetically when unfiltered (aggregate first) — click the exact option
  // instead of relying on Tab picking whichever ranks first.
  await tooltip.getByText('find', { exact: true }).click();
  await expect(mongoConsole.locator('.view-lines')).toContainText('db.widgets.find');

  // Position 3: a `$`-prefixed token, the query-operator vocabulary — and no SQL keyword
  // anywhere, since the mongo mode never registers lang-sql's keyword source.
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  // Opened from the connection root with the database node never expanded: no `treeState.children` entry, so
  // collection-name completion has nothing, but the method/operator positions do not depend on it.
  await connectMongo(page, 'Mongo', 'green', { expand: false });
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator('.suggest-widget.visible');

  await mongoConsole.locator('.view-lines').click();
  await page.keyboard.type('db.');
  // Absence of a popup: no event to await.
  await page.waitForTimeout(300);
  await expect(tooltip).toHaveCount(0);

  await page.keyboard.type('widgets.');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('find');

  expect(consoleErrors).toEqual([]);
});

// Mongo has no field-level schema: the console reads a sample of the documents the collection's document view has loaded,
// keyed by (connectionId, database, collection), never cached server-side. Opening the document view on `widgets`
// (widgetsFixture's port snapshot) fills the sample, with no round trip of its own.
test("autocomplete — Mongo console offers a loaded collection's own field names inside a filter literal (D8)", async ({
  relaunch,
  consoleErrors,
}) => {
  const CONNECTION_ID = 'conn-ac-mongo-fields';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const FIXTURE = widgetsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });

  // Loading widgets' own page (opening its document view) is what fills the sample — the console
  // itself never fetches anything for this.
  await (await findRow(page, WIDGETS_PATH)).dblclick();
  const docView = page.locator('[data-testid="document-view"]');
  await expect(docView).toBeVisible();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  const tooltip = page.locator('.suggest-widget.visible');

  await mongoConsole.locator('.view-lines').click();
  await page.keyboard.type('db.widgets.find({n');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('name');
  // The BSON constructors are still offered, merged not replaced: CodeMirror's fuzzy filter narrows the combined list to
  // what a bare "n" matches (Number* constructors; ObjectId/ISODate/Date have no 'n' and drop out).
  await expect(tooltip).toContainText('NumberLong');
  await page.keyboard.press('Escape');

  // A collection nobody has browsed offers only the constructors: this connection's sample saw only `widgets`.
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
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: redisCreateArgs('Redis'),
      response: CONNECTION_SUMMARY,
    },
    ...redisConnectControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectRedis(page, 'Redis', 'red');

  // Highlighting mode applies here too; completion is restricted to the first token of a statement, never a key or value.
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const redisConsole = page.locator('[data-testid="console-view"]');
  await expect(redisConsole).toBeVisible();
  const tooltip = page.locator('.suggest-widget.visible');

  await redisConsole.locator('.view-lines').click();
  await page.keyboard.type('GE');
  await expect(tooltip).toBeVisible({ timeout: 5_000 });
  await expect(tooltip).toContainText('GET key');
  await page.keyboard.press('Tab');
  await expect(redisConsole.locator('.view-lines')).toContainText('GET');

  // Second token: no completion at all — this is a key name, not a command.
  await page.keyboard.type(' somek');
  // Absence of a popup: no event to await.
  await page.waitForTimeout(300);
  await expect(tooltip).toHaveCount(0);

  expect(consoleErrors).toEqual([]);
});

test('console lint — SQL diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mariadb-4';
  const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'MariaDB', 'amber');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mariadbCreateArgs('MariaDB'),
      response: CONNECTION_SUMMARY,
    },
    ...mariadbConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMariadb(page, 'MariaDB', 'amber');
  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const stringConsole = page.locator('[data-testid="console-view"]');
  await expect(stringConsole).toBeVisible();
  await stringConsole.locator('.view-lines').click();

  // A statement that would run cleanly carries no diagnostic underline.
  await page.keyboard.type('SELECT 1;');
  await expect(stringConsole.locator('.squiggly-error')).toHaveCount(0, { timeout: 5_000 });

  // An unterminated string literal is flagged.
  await page.keyboard.type(" SELECT '");
  await expect(stringConsole.locator('.squiggly-error')).toHaveCount(1, { timeout: 5_000 });

  await openConsoleFromMenu(page, MARIADB_DB_PATH);
  const parenConsole = page.locator('[data-testid="console-view"]');
  await expect(parenConsole).toBeVisible();
  await parenConsole.locator('.view-lines').click();

  // An unbalanced parenthesis is flagged too.
  await page.keyboard.type('SELECT (1;');
  await expect(parenConsole.locator('.squiggly-error')).toHaveCount(1, { timeout: 5_000 });

  expect(consoleErrors).toEqual([]);
});

test('console lint — Mongo diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-mongo-4';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectMongo(page, 'Mongo', 'green', { expand: true, dbPath: MONGO_DB_PATH });
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const mongoConsole = page.locator('[data-testid="console-view"]');
  await expect(mongoConsole).toBeVisible();
  await mongoConsole.locator('.view-lines').click();

  // A statement matching the grammar with a supported method carries no diagnostic.
  await page.keyboard.type('db.widgets.find()');
  await expect(mongoConsole.locator('.squiggly-error')).toHaveCount(0, { timeout: 5_000 });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const methodConsole = page.locator('[data-testid="console-view"]');
  await expect(methodConsole).toBeVisible();
  await methodConsole.locator('.view-lines').click();
  await page.keyboard.type('db.widgets.upsert({})');
  // Beyond the 400ms debounce: Monaco's marker decorations repaint only on a real render tick, and a freshly typed model
  // right after a MonacoHost mount can sit past its debounce with nothing prompting one. An explicit short wait, not just
  // `toHaveCount` polling, makes this reliable.
  await page.waitForTimeout(500);

  // An unsupported method is flagged, worded as mongo/console.ts's parser rejects it. Monaco renders a squiggly as an
  // empty absolutely-positioned div, so the message surfaces only through the marker hover: hover the flagged word instead
  // of reading the decoration's (empty) text.
  const underline = methodConsole.locator('.squiggly-error');
  await expect(underline).toHaveCount(1, { timeout: 5_000 });
  await hoverWord(page, methodConsole, 'upsert');
  const markerHover = page.locator('.monaco-hover:not(.hidden)');
  await expect(markerHover).toBeVisible({ timeout: 5_000 });
  await expect(markerHover).toContainText('upsert');
  await page.mouse.move(0, 0);

  // --- the argument is validated against the app's Mongo shell-literal grammar, not JSON.parse (which would reject valid
  // shell input this console accepts). -------
  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const brokenArgConsole = page.locator('[data-testid="console-view"]');
  await expect(brokenArgConsole).toBeVisible();
  await brokenArgConsole.locator('.view-lines').click();
  await page.keyboard.type('db.widgets.find({a:})');
  await expect(brokenArgConsole.locator('.squiggly-error')).toHaveCount(1, { timeout: 5_000 });

  await openConsoleFromMenu(page, MONGO_DB_PATH);
  const shellLiteralConsole = page.locator('[data-testid="console-view"]');
  await expect(shellLiteralConsole).toBeVisible();
  await shellLiteralConsole.locator('.view-lines').click();
  // A shell constructor call and an unquoted key are both valid shell literals, even though
  // neither would survive a plain JSON.parse — the not-JSON.parse guarantee.
  await page.keyboard.type('db.widgets.find({_id: ObjectId("507f191e810c19729de860ea")})');
  await expect(shellLiteralConsole.locator('.squiggly-error')).toHaveCount(0, {
    timeout: 5_000,
  });

  expect(consoleErrors).toEqual([]);
});

test('console lint — Redis diagnostics (D24)', async ({ relaunch, consoleErrors }) => {
  const CONNECTION_ID = 'conn-ac-redis-2';
  const CONNECTION_SUMMARY = redisConnectionSummary(CONNECTION_ID, 'Redis', 'red');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: redisCreateArgs('Redis'),
      response: CONNECTION_SUMMARY,
    },
    ...redisConnectControl(CONNECTION_ID),
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await connectRedis(page, 'Redis', 'red');

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const stringConsole = page.locator('[data-testid="console-view"]');
  await expect(stringConsole).toBeVisible();
  await stringConsole.locator('.view-lines').click();

  // A well-formed command carries no diagnostic.
  await page.keyboard.type('GET somekey');
  await expect(stringConsole.locator('.squiggly-error')).toHaveCount(0, { timeout: 5_000 });

  // An unterminated quoted string is flagged, reusing redis/console.ts's own tokenizer wording.
  await page.keyboard.type(" SET k '");
  await expect(stringConsole.locator('.squiggly-error')).toHaveCount(1, { timeout: 5_000 });

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const multilineConsole = page.locator('[data-testid="console-view"]');
  await expect(multilineConsole).toBeVisible();
  await multilineConsole.locator('.view-lines').click();

  // Known splitter bug (out of scope): a statement spanning more than one non-empty line warns instead of silently
  // mis-executing. It is one diagnostic (`from` to `to` across both lines), but Monaco's marker decoration cannot render as
  // one inline span across a line break, so there is one `.squiggly-warning` div per line.
  await page.keyboard.type('GET a\nGET b');
  await expect(multilineConsole.locator('.squiggly-warning')).toHaveCount(2, {
    timeout: 5_000,
  });

  expect(consoleErrors).toEqual([]);
});
