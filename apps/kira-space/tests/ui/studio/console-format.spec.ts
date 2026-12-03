import type { Locator, Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import {
  connectMongo,
  connectRedis,
  createConnection,
  openConsoleFromMenu,
} from './support/connect';
import { mongoCreateArgs, postgresCreateArgs, redisCreateArgs } from './support/connectionArgs';
import { typeInto } from './support/editor';
import { editorText } from './support/editorText';
import {
  connectAndExpandControl as mongoConnectAndExpandControl,
  mongoConnectionSummary,
} from './support/mongoFixture';
import {
  APP_PATH,
  DB_PATH,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import {
  connectControl as redisConnectControl,
  redisConnectionSummary,
} from './support/redisFixture';
import { connectionRow, expandRow, openRowMenu } from './support/tree';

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
  await expandRow(page, APP_PATH);
}

/** `editorText()`, not `.innerText()` — Monaco virtualises `.view-lines` (only the currently
 *  rendered subset of a large document is ever a real DOM child), so reading the model's own
 *  value through `MonacoHost.vue`'s debug-hook attribute is the only way to get
 *  the *whole* document back, not just whatever happens to be on screen. */
async function consoleText(view: Locator): Promise<string> {
  return editorText(view);
}

test('Query console — Format reformats a Postgres statement in place', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-format-pg';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format DB', 'green');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format DB', 'green');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'SELECT a,b FROM t WHERE a=1 AND b IN (SELECT x FROM y)');

  const before = Date.now();
  await page.click('[data-testid="console-format"]');
  // Matches the reformatted shape specifically (a lone "SELECT" first line) — the *unformatted*
  // source also starts with the substring "SELECT", so a bare prefix match would pass before
  // Format's own async work lands.
  await expect.poll(() => consoleText(view)).toMatch(/^SELECT\n/);
  console.log(`P13 §6.2 first Format press (cold import + format), ms: ${Date.now() - before}`);

  const text = await consoleText(view);
  const lines = text.split('\n');
  expect(lines[0]).toBe('SELECT');
  expect(lines).toContain('  a,');
  expect(lines).toContain('  b');
  expect(lines).toContain('FROM');
});

test('Query console — Format on unparseable SQL leaves the text untouched', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-pg-err';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format Err DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Err DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Err DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const broken = 'select from where (((';
  await typeInto(view, page, broken);
  await page.click('[data-testid="console-format"]');

  const strip = view.locator('[data-testid="console-format-error"]');
  await expect(strip).toBeVisible();
  // F5's own guard: the library's raw parse dump (a multi-thousand-character nearley
  // expectation list) must never reach the UI — only its first line is fit to show.
  const stripText = (await strip.innerText()).trim();
  expect(stripText.split('\n')).toHaveLength(1);
  expect(await consoleText(view)).toBe(broken);

  await view.locator('.view-lines').click();
  await page.keyboard.type('x');
  await expect(strip).toHaveCount(0);
});

test('Query console — one unparseable statement no longer blocks the rest (P19 D13)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-partial';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format Partial DB', 'cyan');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Partial DB', 'cyan'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Partial DB', 'cyan');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select a,b from t;\n\\dt');
  await page.click('[data-testid="console-format"]');

  await expect(view.locator('[data-testid="console-format-error"]')).toHaveCount(0);
  const warning = view.locator('[data-testid="console-format-warning"]');
  await expect(warning).toBeVisible();
  await expect(warning).toContainText('Formatted 1 of 2 statements');
  await expect(warning).toContainText('Statement 2');

  const text = await consoleText(view);
  expect(text).toContain('\\dt'); // the broken statement, verbatim
  const lines = text.split('\n');
  expect(lines[0]).toBe('select'); // the first statement still reformatted (keywordCase: preserve)
});

test('Query console — pressing Format twice shows "Already formatted" the second time (P19 D13)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-twice';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format Twice DB', 'magenta');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Twice DB', 'magenta'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Twice DB', 'magenta');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select a,b from t');
  await page.click('[data-testid="console-format"]');
  // Format applies off the main thread; a second press before it lands re-formats the unformatted
  // text and never reports "Already formatted".
  await expect.poll(() => consoleText(view)).toMatch(/^select\n/);
  await expect(view.locator('[data-testid="console-format-note"]')).toHaveCount(0);

  await page.click('[data-testid="console-format"]');
  const note = view.locator('[data-testid="console-format-note"]');
  await expect(note).toBeVisible();
  // P22b D13: reworded to name the reason (indentation-only, ClickHouse's own identifier
  // hazard) rather than assert a bare null result.
  await expect(note).toContainText(
    'Already formatted. Format only changes indentation; keywords keep the case you typed',
  );
});

// The reported symptom: a user writes `select * from t;`, presses Format, and watches their
// semicolon disappear.
test("Query console — Format keeps the document's last semicolon (P22b D12)", async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-semicolon';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Format Semicolon DB',
    'magenta',
  );
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Semicolon DB', 'magenta'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Semicolon DB', 'magenta');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select 1;');
  await page.click('[data-testid="console-format"]');
  const text = await consoleText(view);
  expect(text.trim().endsWith(';')).toBe(true);
});

test('Query console — Format reformats a Mongo aggregate pipeline', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-format-mongo';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Format Mongo', 'green');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Format Mongo'),
      response: CONNECTION_SUMMARY,
    },
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectMongo(page, 'Format Mongo', 'green');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'db.widgets.aggregate([{$match:{a:1}},{$group:{_id:"$a"}}])');
  await page.click('[data-testid="console-format"]');

  const lines = (await consoleText(view)).split('\n');
  expect(lines[0]).toBe('db.widgets.aggregate([');
  expect(lines.some((l) => l.trim() === '"$match": {')).toBe(true);
  expect(lines.some((l) => l.trim() === '"$group": {')).toBe(true);
});

test('Query console — Redis has no Format button (D6)', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-format-redis';
  const CONNECTION_SUMMARY = redisConnectionSummary(CONNECTION_ID, 'Format Redis', 'red');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: redisCreateArgs('Format Redis'),
      response: CONNECTION_SUMMARY,
    },
    ...redisConnectControl(CONNECTION_ID),
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectRedis(page, 'Format Redis', 'red');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await expect(view.locator('[data-testid="console-run-statement"]')).toBeVisible();
  await expect(view.locator('[data-testid="console-format"]')).toHaveCount(0);
});

test('Query console — Format leaves the caret in the statement it was in, so Run statement still targets it (P19 D12)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-caret';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format Caret DB', 'amber');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Caret DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page, stream } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Caret DB', 'amber');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, 'select 1 as a;\nselect 2 as b;\nselect 3 as c;');
  await expect(view.locator('.view-line')).toHaveCount(3);

  // Escape first closes any completion popup still open from typing, which would otherwise steal
  // the Up arrow to navigate its own suggestion list instead of moving the real caret.
  await page.keyboard.press('Escape');
  await page.keyboard.press('ArrowUp');
  // ArrowUp alone preserves the goal column, which (typing left the caret at the very end of
  // line 3, the same column as line 2's own last character) lands exactly on the boundary
  // between statement 2 and statement 3 rather than inside statement 2 — Home moves it
  // unambiguously into the middle of line 2's own text instead.
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');

  await page.click('[data-testid="console-format"]');
  // Formatting rewrote every offset in the document — this is only proof the press itself
  // completed, not that the caret landed anywhere in particular.
  await expect.poll(() => consoleText(view)).toContain('as c');

  await page.click('[data-testid="console-run-statement"]');
  const executed = (await stream.ops()).filter((o) => o.op === DATA_OP.execute).at(-1);
  const statements = (executed?.payload as { statements?: string[] } | undefined)?.statements;
  expect(statements).toHaveLength(1);
  expect(statements?.[0]).toContain('as b');
  expect(statements?.[0]).not.toContain('as a');
  expect(statements?.[0]).not.toContain('as c');
});

// No artificial delay anywhere in this test — that immediacy is exactly what triggered the bug.
test('Query console — Format immediately after typing, then undo, restores the typed text (not empty)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-undo';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Format Undo DB', 'red');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format Undo DB', 'red'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format Undo DB', 'red');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const original = 'SELECT a,b FROM t WHERE a=1 AND b IN (SELECT x FROM y)';
  await typeInto(view, page, original);
  await page.click('[data-testid="console-format"]');
  // Matches the reformatted shape (a lone "SELECT" first line), not merely the "SELECT" prefix
  // the unformatted source already has — the same reason the first test in this file does.
  await expect.poll(() => consoleText(view)).toMatch(/^SELECT\n/);

  await view.locator('.view-lines').click();
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(() => consoleText(view)).toBe(original);
});

// Format-undo-format is the deterministic repro: the second Format's result is byte-identical to
// the first (which `localDoc` still holds), so it's exactly the write the old code silently
// dropped.
test('Query console — Format after an undo reaches the editor even when the result repeats a prior format (P89)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-format-after-undo';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Format After Undo DB',
    'grey',
  );
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: postgresCreateArgs('Format After Undo DB', 'grey'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page, 'Format After Undo DB', 'grey');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  const original = 'SELECT a,b FROM t WHERE a=1';
  await typeInto(view, page, original);
  await page.click('[data-testid="console-format"]');
  await expect.poll(() => consoleText(view)).toMatch(/^SELECT\n/);

  await view.locator('.view-lines').click();
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(() => consoleText(view)).toBe(original);

  // The bug: this used to leave the editor showing `original` (one line), since the reformatted
  // text is byte-identical to what `localDoc` already held from the first Format.
  await page.click('[data-testid="console-format"]');
  await expect.poll(() => consoleText(view)).toMatch(/^SELECT\n/);
  await expect(view.locator('[data-testid="console-format-note"]')).toHaveCount(0);
});
