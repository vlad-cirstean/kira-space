import type { Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import {
  connectAndExpand,
  connectionCreateArgs,
  createConnection,
  openConsoleFromMenu,
} from './support/connect';
import { mongoCreateArgs } from './support/connectionArgs';
import { executeSnap, intColumnPage, numberPage } from './support/consolePages';
import { typeInto } from './support/editor';
import { editorText } from './support/editorText';
import {
  DB_PATH as MONGO_DB_PATH,
  connectAndExpandControl as mongoConnectAndExpandControl,
  mongoConnectionSummary,
  WIDGETS_PATH,
} from './support/mongoFixture';
import {
  APP_PATH,
  DB_PATH,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, expandRow, openRowMenu } from './support/tree';

// Real captures of app.order_items' execute() responses (scripts/capture-postgres-tree.ts,
// including the real "relation ... does not exist" error text).

const UNDO_KEY = process.platform === 'darwin' ? 'Meta+z' : 'Control+z';
const REDO_KEY = process.platform === 'darwin' ? 'Meta+Shift+z' : 'Control+y';

const INVOICE_SEQ_PATH = `${APP_PATH}/sequence:invoice_number_seq`;
const FULL_NAME_PATH = `${APP_PATH}/function:full_name`;
const SEQUENCES_FOLDER_PATH = `${APP_PATH}#sequence`;
const FUNCTIONS_FOLDER_PATH = `${APP_PATH}#function`;

test('Query console — open, run statement/all, errors, saved queries', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console DB', 'green');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const SAVED_QUERY = {
    kind: 'console' as const,
    id: 'saved-query-1',
    connectionId: CONNECTION_ID,
    path: ORDER_ITEMS_PATH,
    name: 'My saved query',
    pinned: false,
    createdAt: '2026-01-01T00:00:00.000Z',
    usedAt: null,
    body: { text: 'SELECT 42 AS answer;' },
  };

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    // First open of the saved-queries popover: nothing saved yet.
    {
      channel: IPC.queriesListConsole,
      args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH },
      response: [],
    },
    {
      channel: IPC.queriesListConsole,
      args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH },
      response: [SAVED_QUERY],
    },
    {
      channel: IPC.queriesSaveConsole,
      args: {
        connectionId: CONNECTION_ID,
        path: ORDER_ITEMS_PATH,
        name: 'My saved query',
        body: { text: 'SELECT 42 AS answer;' },
        pinned: false,
      },
      response: SAVED_QUERY,
    },
    { channel: IPC.queriesTouch, args: { id: SAVED_QUERY.id }, response: undefined },
  ];

  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 10 AS a'], [numberPage('a', '10')]),
    executeSnap(CONNECTION_ID, ['SELECT 20 AS b'], [numberPage('b', '20')]),
    executeSnap(
      CONNECTION_ID,
      ['SELECT 10 AS a', 'SELECT 20 AS b'],
      [numberPage('a', '10'), numberPage('b', '20')],
    ),
    {
      op: DATA_OP.execute,
      payload: {
        connectionId: CONNECTION_ID,
        path: ORDER_ITEMS_PATH,
        statements: ['SELECT * FROM this_table_does_not_exist_zzz'],
      },
      error: {
        code: 'E_QUERY',
        message: 'relation "this_table_does_not_exist_zzz" does not exist',
      },
    },
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console DB', 'green');

  await openRowMenu(page, '');
  await expect(page.locator('[data-testid="menu-item-open-console"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, DB_PATH);
  await expect(page.locator('[data-testid="menu-item-open-console"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await expect(page.locator('[data-testid="menu-item-open-console"]')).toBeVisible();
  await page.keyboard.press('Escape');

  await expandRow(page, SEQUENCES_FOLDER_PATH);
  await expandRow(page, FUNCTIONS_FOLDER_PATH);

  await openRowMenu(page, INVOICE_SEQ_PATH);
  await expect(page.locator('[data-testid="menu-item-open-console"]')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await openRowMenu(page, FULL_NAME_PATH);
  await expect(page.locator('[data-testid="menu-item-open-console"]')).toHaveCount(0);
  await page.keyboard.press('Escape');

  const tabsBeforeOpen = await page.locator('[data-testid="tab"]').count();
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleTab1 = page.locator('[data-testid="tab"][data-active="true"]');
  await expect(consoleTab1).toHaveAttribute('data-tab-kind', 'console');
  expect(await page.locator('[data-testid="tab"]').count()).toBe(tabsBeforeOpen + 1);

  const consoleView1 = page.locator('[data-testid="console-view"]');
  await expect(consoleView1).toBeVisible();
  await expect(consoleView1.locator('[data-testid="console-target"]')).toHaveText('order_items');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  expect(await page.locator('[data-testid="tab"]').count()).toBe(tabsBeforeOpen + 2);
  const consoleTab1Id = (await consoleTab1.getAttribute('data-tab-id')) as string;
  await page.locator(`[data-testid="tab"][data-tab-id="${consoleTab1Id}"]`).click();
  await expect(consoleView1).toBeVisible();

  await typeInto(consoleView1, page, 'SELECT 10 AS a;');
  await page.click('[data-testid="console-run-statement"]');
  const results1 = consoleView1.locator('[data-testid="console-result-grid"]');
  const resultTabs1 = consoleView1.locator('[data-testid="console-result-tab"]');
  await expect(results1).toHaveCount(1);
  await expect(results1.first()).toContainText('10');

  await typeInto(consoleView1, page, '\nSELECT 20 AS b;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs1).toHaveCount(2);
  await expect(results1).toHaveCount(1);
  await expect(results1.first()).toContainText('20');
  await expect(consoleView1.locator('[data-testid="console-status"]')).toContainText('2 results');

  await page.click('[data-testid="console-run-all"]');
  await expect(resultTabs1).toHaveCount(4);
  await expect(consoleView1.locator('[data-testid="console-status"]')).toContainText('4 results');
  await expect(results1.first()).toContainText('10');
  await resultTabs1.nth(1).click();
  await expect(results1.first()).toContainText('20');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView2 = page.locator('[data-testid="console-view"]');
  await typeInto(consoleView2, page, 'SELECT * FROM this_table_does_not_exist_zzz;');
  await page.click('[data-testid="console-run-all"]');
  const error2 = consoleView2.locator('[data-testid="console-error"]');
  await expect(error2).toBeVisible();
  await expect(error2).toContainText(/does not exist/i);

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView3 = page.locator('[data-testid="console-view"]');
  await typeInto(consoleView3, page, 'SELECT 42 AS answer;');
  await page.click('[data-testid="console-saved-toggle"]');
  await page.click('[data-testid="console-save-current"]');
  await expect(page.locator('[data-testid="text-prompt"]')).toBeVisible();
  await page.fill('[data-testid="text-prompt-input"]', 'My saved query');
  await page.click('[data-testid="text-prompt-ok"]');
  await expect(
    page.locator('[data-testid="console-saved-entry"]', { hasText: 'My saved query' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="console-saved-menu"]')).toHaveCount(0);

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView4 = page.locator('[data-testid="console-view"]');
  await page.click('[data-testid="console-saved-toggle"]');
  const savedEntry = page.locator('[data-testid="console-saved-entry"]', {
    hasText: 'My saved query',
  });
  await expect(savedEntry).toBeVisible();
  await savedEntry.click();
  await expect.poll(() => editorText(consoleView4)).toContain('SELECT 42 AS answer;');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView5 = page.locator('[data-testid="console-view"]');

  async function pressUndoUntil(key: string, expected: string): Promise<void> {
    for (let i = 0; i < 10; i++) {
      if ((await editorText(consoleView5)) === expected) return;
      await page.keyboard.press(key);
    }
    await expect.poll(() => editorText(consoleView5)).toBe(expected);
  }

  await typeInto(consoleView5, page, 'SELECT 1;');
  await expect.poll(() => editorText(consoleView5)).toContain('SELECT 1;');
  await pressUndoUntil(UNDO_KEY, '');
  await pressUndoUntil(REDO_KEY, 'SELECT 1;');

  await typeInto(consoleView5, page, ' -- more');
  await expect.poll(() => editorText(consoleView5)).toBe('SELECT 1; -- more');
  await pressUndoUntil(UNDO_KEY, 'SELECT 1;');
  await pressUndoUntil(REDO_KEY, 'SELECT 1; -- more');

  await page.click('[data-testid="console-saved-toggle"]');
  await page.locator('[data-testid="console-saved-entry"]', { hasText: 'My saved query' }).click();
  await expect.poll(() => editorText(consoleView5)).toContain('SELECT 42 AS answer;');
  await page.keyboard.press(UNDO_KEY);
  await expect.poll(() => editorText(consoleView5)).toBe('SELECT 1; -- more');
  await page.keyboard.type('!');
  await expect.poll(() => editorText(consoleView5)).toBe('SELECT 1; -- more!');
});

test('Query console — result-set strip, new-vs-reuse toggle, find toolbar (P40)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-p40';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console Results DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Results DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 1 AS n'], [numberPage('n', '1')]),
    executeSnap(CONNECTION_ID, ['SELECT 2 AS n'], [numberPage('n', '2')]),
    executeSnap(CONNECTION_ID, ['SELECT 3 AS n'], [numberPage('n', '3')]),
    executeSnap(
      CONNECTION_ID,
      ['SELECT 4 AS n UNION ALL SELECT 55 AS n ORDER BY n'],
      [intColumnPage('n', ['4', '55'])],
    ),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Results DB', 'blue');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const resultTabs = consoleView.locator('[data-testid="console-result-tab"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  const newResultToggle = consoleView.locator('[data-testid="console-new-result-toggle"]');
  await expect(newResultToggle).toHaveAttribute('aria-pressed', 'false');

  await typeInto(consoleView, page, 'SELECT 1 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs).toHaveCount(1);
  await expect(results).toContainText('1');

  await typeInto(consoleView, page, '\nSELECT 2 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs).toHaveCount(2);
  await expect(results).toContainText('2');

  await resultTabs.nth(0).click();
  await expect(resultTabs.nth(0)).toHaveClass(/is-active/);
  await expect(results).toHaveCount(1);
  await expect(results).toContainText('1');

  // --- ×: closes one result set; the remaining chip renumbers, a neighbour becomes active -
  await resultTabs.nth(0).locator('[data-testid="console-result-close"]').click();
  await expect(resultTabs).toHaveCount(1);
  await expect(resultTabs.first()).toContainText('Result 1');
  await expect(results).toContainText('2');

  await newResultToggle.click();
  await expect(newResultToggle).toHaveAttribute('aria-pressed', 'true');

  await typeInto(consoleView, page, '\nSELECT 3 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs).toHaveCount(1);
  await expect(results).toContainText('3');

  await typeInto(consoleView, page, '\nSELECT 4 AS n UNION ALL SELECT 55 AS n ORDER BY n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(2);

  await page.click('[data-testid="console-search"]');
  const searchToolbar = consoleView.locator('[data-testid="console-search-bar"]');
  await expect(searchToolbar).toBeVisible();
  await page.fill('[data-testid="console-search-input"]', '55');
  await expect(searchToolbar.locator('[data-testid="console-search-count"]')).toContainText(
    '1 of 1',
  );

  await page.click('[data-testid="console-search-filter-rows"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(1);
  await expect(results).toContainText('55');

  await page.click('[data-testid="console-search-close"]');
  await expect(searchToolbar).toHaveCount(0);
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(2);
});

// Concretely: click row n=2 (page row 1) unfiltered, then filter to n=2 and n=4 (page rows 1 and
// 3), which renumbers n=4 onto display position 1, the slot a stale highlight would still point at.
test('Query console — a filter change clears the tabular selection, and a gutter click selects the whole row (P19 D8)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-select-filter';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Console Select Filter DB',
    'amber',
  );
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Select Filter DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(
      CONNECTION_ID,
      [
        'SELECT 1 AS n UNION ALL SELECT 2 AS n UNION ALL SELECT 3 AS n UNION ALL SELECT 4 AS n UNION ALL SELECT 5 AS n ORDER BY n',
      ],
      [intColumnPage('n', ['1', '2', '3', '4', '5'])],
    ),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Select Filter DB', 'amber');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(
    consoleView,
    page,
    'SELECT 1 AS n UNION ALL SELECT 2 AS n UNION ALL SELECT 3 AS n UNION ALL SELECT 4 AS n UNION ALL SELECT 5 AS n ORDER BY n;',
  );
  await page.click('[data-testid="console-run-statement"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(5);

  const cellAt = (row: number) =>
    results.locator(
      `[data-testid="console-result-row"][data-row="${row}"] [data-testid="console-result-cell"][data-column="n"]`,
    );
  // The gutter cell sits in the same row node as the data cells.
  const gutterAt = (row: number) =>
    results.locator(`.slick-row[data-row="${row}"] [data-testid="console-result-gutter-cell"]`);

  await cellAt(1).click();
  await expect(cellAt(1)).toHaveClass(/kira-cell-selected/);

  // --- filter to n=2/n=4 (page rows 1 and 3): the selection clears outright, not just when the
  // selected row itself drops out of view --------------------------------------------------------
  await page.click('[data-testid="console-search"]');
  const searchToolbar = consoleView.locator('[data-testid="console-search-bar"]');
  await expect(searchToolbar).toBeVisible();
  await page.click('[data-testid="console-search-regex"]');
  await page.fill('[data-testid="console-search-input"]', '^[24]$');
  await expect(searchToolbar.locator('[data-testid="console-search-count"]')).toContainText('of 2');
  await page.click('[data-testid="console-search-filter-rows"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(2);
  await expect(results.locator('.kira-cell-selected')).toHaveCount(0);

  await gutterAt(1).click();
  await expect(cellAt(1)).toHaveClass(/kira-cell-selected/);
});

test('Query console — the one-cell selection highlight clears (not jumps) when its own row is filtered out (finding 2)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-select-filtered-out';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Console Select Filtered Out DB',
    'amber',
  );
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Select Filtered Out DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(
      CONNECTION_ID,
      [
        'SELECT 1 AS n UNION ALL SELECT 2 AS n UNION ALL SELECT 3 AS n UNION ALL SELECT 4 AS n UNION ALL SELECT 5 AS n ORDER BY n',
      ],
      [intColumnPage('n', ['1', '2', '3', '4', '5'])],
    ),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Select Filtered Out DB', 'amber');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(
    consoleView,
    page,
    'SELECT 1 AS n UNION ALL SELECT 2 AS n UNION ALL SELECT 3 AS n UNION ALL SELECT 4 AS n UNION ALL SELECT 5 AS n ORDER BY n;',
  );
  await page.click('[data-testid="console-run-statement"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(5);

  const cellAt = (row: number) =>
    results.locator(
      `[data-testid="console-result-row"][data-row="${row}"] [data-testid="console-result-cell"][data-column="n"]`,
    );

  await cellAt(2).click();
  await expect(cellAt(2)).toHaveClass(/kira-cell-selected/);

  await page.click('[data-testid="console-search"]');
  const searchToolbar = consoleView.locator('[data-testid="console-search-bar"]');
  await expect(searchToolbar).toBeVisible();
  await page.click('[data-testid="console-search-regex"]');
  await page.fill('[data-testid="console-search-input"]', '^[1245]$');
  await expect(searchToolbar.locator('[data-testid="console-search-count"]')).toContainText('of 4');
  await page.click('[data-testid="console-search-filter-rows"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(4);

  // The highlight cleared entirely — it did not jump onto n=4's cell, the display position (2)
  // n=3's stale slot used to occupy (n=3's own row, `data-row="2"`, no longer renders at all).
  await expect(results.locator('.kira-cell-selected')).toHaveCount(0);
});

// A result chip's own right-click menu — Close, Close others, Close to the right, each
// acting on the clicked chip and disabled (never hidden) when it would be a no-op.
test('Query console — result-tab right-click: close, close others, close to the right (P42)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-p42';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console Menu DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Menu DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 1 AS n'], [numberPage('n', '1')]),
    executeSnap(CONNECTION_ID, ['SELECT 2 AS n'], [numberPage('n', '2')]),
    executeSnap(CONNECTION_ID, ['SELECT 3 AS n'], [numberPage('n', '3')]),
    executeSnap(CONNECTION_ID, ['SELECT 4 AS n'], [numberPage('n', '4')]),
    executeSnap(CONNECTION_ID, ['SELECT 5 AS n'], [numberPage('n', '5')]),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Menu DB', 'blue');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const resultTabs = consoleView.locator('[data-testid="console-result-tab"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(consoleView, page, 'SELECT 1 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await typeInto(consoleView, page, '\nSELECT 2 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await typeInto(consoleView, page, '\nSELECT 3 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs).toHaveCount(3);

  await resultTabs.nth(1).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-close-other-results"]');
  await expect(resultTabs).toHaveCount(1);
  await expect(results).toContainText('2');

  await typeInto(consoleView, page, '\nSELECT 4 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await typeInto(consoleView, page, '\nSELECT 5 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(resultTabs).toHaveCount(3);

  await resultTabs.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-close-results-to-the-right"]');
  await expect(resultTabs).toHaveCount(1);
  await expect(results).toContainText('2');

  // --- disabled, never hidden, when it would be a no-op — the sole surviving chip's own menu -
  await resultTabs.first().click({ button: 'right' });
  await expect(page.locator('[data-testid="menu-item-close-other-results"]')).toHaveAttribute(
    'data-disabled',
    '',
  );
  await expect(
    page.locator('[data-testid="menu-item-close-results-to-the-right"]'),
  ).toHaveAttribute('data-disabled', '');

  await page.click('[data-testid="menu-item-close"]');
  await expect(page.locator('[data-testid="console-results"]')).toHaveCount(0);
});

// Regression test — duplicate column names in an ad-hoc result (routine for a JOIN where both sides
// have an `id` column, or `SELECT 1 AS x, 2 AS x`).
function dupColumnPage(values: [string, string]): LogicalPage {
  const columns: ColumnDescriptor[] = [
    {
      name: 'dup',
      dataType: 'int4',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
    {
      name: 'dup',
      dataType: 'int4',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
  ];
  return {
    kind: 'tabular',
    columns,
    rows: [values],
    position: {
      offset: 0,
      pageSize: 1,
      hasMore: false,
      nextToken: null,
      prevToken: null,
      strategy: 'offset',
    },
    truncatedCells: 0,
  };
}

test('Query console — two duplicate-named columns render and select their own distinct values', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-dup-cols';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console Dup DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Dup DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 111 AS dup, 222 AS dup'], [dupColumnPage(['111', '222'])]),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Dup DB', 'blue');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(consoleView, page, 'SELECT 111 AS dup, 222 AS dup;');
  await page.click('[data-testid="console-run-statement"]');

  const row0 = results.locator('[data-testid="console-result-row"][data-row="0"]');
  const firstDupCell = row0.locator('[data-testid="console-result-cell"][data-col-index="0"]');
  const secondDupCell = row0.locator('[data-testid="console-result-cell"][data-col-index="1"]');

  await expect(firstDupCell).toHaveText('111');
  await expect(secondDupCell).toHaveText('222');

  // CellEditorView's own host, migrated to MonacoHost (P60a) — same host the console's own query
  // editor right above it now uses too (P60b), both read through the identical helper.
  const cellEditorText = () => editorText(page.locator('[data-testid="cell-editor-panel"]'));

  await firstDupCell.click();
  await expect(page.locator('[data-testid="cell-editor"]')).toBeVisible();
  await expect.poll(cellEditorText).toBe('111');

  await secondDupCell.click();
  await expect.poll(cellEditorText).toBe('222');
});

// Reproduced here concretely: a short value in the first "dup" column, a much longer one in the
// second — pre-fix, both columns render at the second (longer) column's own measured width;
// post-fix, the first stays narrow.
test("Query console — two duplicate-named columns each measure their own width, not the last one's (finding 6)", async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-dup-cols-width';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Console Dup Width DB',
    'cyan',
  );
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const LONG_VALUE = '123456789012345678901234567890123456789012345678901234567890';

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Dup Width DB', 'cyan'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 1 AS dup, 2 AS dup'], [dupColumnPage(['1', LONG_VALUE])]),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Console Dup Width DB', 'cyan');

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(consoleView, page, 'SELECT 1 AS dup, 2 AS dup;');
  await page.click('[data-testid="console-run-statement"]');

  const row0 = results.locator('[data-testid="console-result-row"][data-row="0"]');
  const firstDupCell = row0.locator('[data-testid="console-result-cell"][data-col-index="0"]');
  const secondDupCell = row0.locator('[data-testid="console-result-cell"][data-col-index="1"]');
  await expect(firstDupCell).toHaveText('1');
  await expect(secondDupCell).toHaveText(LONG_VALUE);

  const firstWidth = await firstDupCell.evaluate((el) => el.getBoundingClientRect().width);
  const secondWidth = await secondDupCell.evaluate((el) => el.getBoundingClientRect().width);
  expect(secondWidth - firstWidth).toBeGreaterThan(100);
});

function twoColPage(rows: [string, string][]): LogicalPage {
  const columns: ColumnDescriptor[] = [
    {
      name: 'a',
      dataType: 'int4',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
    {
      name: 'b',
      dataType: 'int4',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
  ];
  return {
    kind: 'tabular',
    columns,
    rows: rows.map(([a, b]) => [a, b]),
    position: {
      offset: 0,
      pageSize: rows.length,
      hasMore: false,
      nextToken: null,
      prevToken: null,
      strategy: 'offset',
    },
    truncatedCells: 0,
  };
}

test('Query console — a tabular selection copies as TSV/CSV/JSON, rows/columns/ranges alike (P19 D9/D10)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-copy-selection';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console Copy DB', 'cyan');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Console Copy DB', 'cyan'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    executeSnap(
      CONNECTION_ID,
      ['SELECT 1 AS a, 2 AS b UNION ALL SELECT 3 AS a, 4 AS b UNION ALL SELECT 5 AS a, 6 AS b'],
      [
        twoColPage([
          ['1', '2'],
          ['3', '4'],
          ['5', '6'],
        ]),
      ],
    ),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await installClipboardSpy(page);
  await connectAndExpand(page, 'Console Copy DB', 'cyan');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');

  await typeInto(
    consoleView,
    page,
    'SELECT 1 AS a, 2 AS b UNION ALL SELECT 3 AS a, 4 AS b UNION ALL SELECT 5 AS a, 6 AS b;',
  );
  await page.click('[data-testid="console-run-statement"]');
  await expect(results.locator('[data-testid="console-result-row"]')).toHaveCount(3);

  const cellAt = (row: number, col: number) =>
    results.locator(
      `[data-testid="console-result-row"][data-row="${row}"] [data-testid="console-result-cell"][data-col-index="${col}"]`,
    );
  const gutterAt = (row: number) =>
    results.locator(`.slick-row[data-row="${row}"] [data-testid="console-result-gutter-cell"]`);
  const headerAt = (col: number) =>
    results.locator(
      `[data-testid="console-result-header-cell"][data-column="${col === 0 ? 'a' : 'b'}"]`,
    );

  await gutterAt(0).click();
  await expect(cellAt(0, 0)).toHaveClass(/kira-cell-selected/);
  await expect(cellAt(0, 1)).toHaveClass(/kira-cell-selected/);
  await gutterAt(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-rows"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-rows-tsv"]');
  expect(await lastClipboardWrite(page)).toBe('1\t2');

  await headerAt(1).click();
  await expect(cellAt(0, 1)).toHaveClass(/kira-cell-selected/);
  await expect(cellAt(1, 1)).toHaveClass(/kira-cell-selected/);
  await headerAt(1).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-column"]');
  expect(await lastClipboardWrite(page)).toBe('2\n4\n6');

  await cellAt(0, 0).click();
  await cellAt(1, 1).click({ modifiers: ['Shift'] });
  await expect(cellAt(0, 0)).toHaveClass(/kira-cell-selected/);
  await expect(cellAt(1, 1)).toHaveClass(/kira-cell-selected/);
  await expect(cellAt(2, 0)).not.toHaveClass(/kira-cell-selected/);

  await cellAt(0, 0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy"]');
  expect(await lastClipboardWrite(page)).toBe('1\t2\n3\t4');

  await cellAt(2, 0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-as-json"]');
  expect(await lastClipboardWrite(page)).toBe(JSON.stringify('5'));

  await cellAt(0, 0).click();
  await cellAt(1, 1).click({ modifiers: ['Shift'] });
  await cellAt(0, 1).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-as-csv"]');
  expect(await lastClipboardWrite(page)).toBe('1,2\r\n3,4');

  await gutterAt(0).click();
  await gutterAt(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-rows"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-rows-json"]');
  expect(await lastClipboardWrite(page)).toBe(JSON.stringify([{ a: '1', b: '2' }], null, 2));
});

async function clipboardJsonLength(page: Page): Promise<number> {
  try {
    const parsed = JSON.parse(await lastClipboardWrite(page));
    return Array.isArray(parsed) ? parsed.length : -1;
  } catch {
    return -1;
  }
}

test('Query console — a Mongo document result copies as JSON, one row or all displayed (P19 D6/D11)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-doc-copy';
  const CONNECTION_SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'Console Doc Copy', 'green');
  const BODIES = [
    '{"_id":{"$oid":"000000000000000000000000"},"name":"alpha"}',
    '{"_id":{"$oid":"000000000000000000000001"},"name":"beta"}',
    '{"_id":{"$oid":"000000000000000000000002"},"name":"gamma"}',
  ];
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: mongoCreateArgs('Console Doc Copy'),
      response: CONNECTION_SUMMARY,
    },
    ...mongoConnectAndExpandControl(CONNECTION_ID),
  ];
  const PORT: PortSnapshot[] = [
    {
      op: DATA_OP.execute,
      payload: {
        connectionId: CONNECTION_ID,
        path: WIDGETS_PATH,
        statements: ['db.widgets.find()'],
      },
      response: {
        kind: 'execute',
        pages: [
          {
            kind: 'document',
            ids: BODIES.map((_, i) => `{"$oid":"00000000000000000000000${i}"}`),
            bodies: BODIES,
            position: {
              offset: 0,
              pageSize: 3,
              hasMore: false,
              nextToken: null,
              prevToken: null,
              strategy: 'offset',
            },
          },
        ],
      },
    },
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await installClipboardSpy(page, { lazy: true });
  await createConnection(page, 'mongodb', 'Console Doc Copy');
  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, MONGO_DB_PATH);
  await openConsoleFromMenu(page, WIDGETS_PATH);

  const consoleView = page.locator('[data-testid="console-view"]');
  const results = consoleView.locator('[data-testid="console-result-grid"]');
  await typeInto(consoleView, page, 'db.widgets.find()');
  await page.click('[data-testid="console-run-statement"]');
  const docRows = results.locator('[data-testid="console-result-doc-row"]');
  await expect(docRows).toHaveCount(3);

  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-as-json"]');
  expect(await lastClipboardWrite(page)).toContain('"name": "alpha"');

  // --- this row, Plain JSON (real-interaction fix — the normal/default copy button still
  // produced $oid/$date-wrapped JSON; the new, listed-first Plain JSON format does not) ---------
  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-plain-json"]');
  const copiedPlain = await lastClipboardWrite(page);
  expect(copiedPlain).not.toContain('$oid');
  expect(JSON.parse(copiedPlain)).toMatchObject({ name: 'alpha' });

  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-document-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-document"]');
  expect(await lastClipboardWrite(page)).toContain('ObjectId("000000000000000000000000")');

  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-all-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-all-as-json"]');
  // Copy all encodes on a worker, so the clipboard write lands after the click returns.
  await expect.poll(() => clipboardJsonLength(page)).toBe(3);

  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-all-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-all-shell"]');
  await expect.poll(async () => (await lastClipboardWrite(page)).split('\n').length).toBe(3);
  const allShell = await lastClipboardWrite(page);
  expect(allShell).toContain('ObjectId("000000000000000000000000")');

  await page.click('[data-testid="console-search"]');
  const searchToolbar = consoleView.locator('[data-testid="console-search-bar"]');
  await expect(searchToolbar).toBeVisible();
  await page.fill('[data-testid="console-search-input"]', 'beta');
  await expect(searchToolbar.locator('[data-testid="console-search-count"]')).toContainText('of 1');
  await page.click('[data-testid="console-search-filter-rows"]');
  await expect(docRows).toHaveCount(1);

  await docRows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.locator('[data-testid="menu-item-copy-all-submenu"]').hover();
  await expect(page.locator('[data-testid="context-submenu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-copy-all-as-json"]');
  await expect.poll(() => clipboardJsonLength(page)).toBe(1);
  const filtered = JSON.parse(await lastClipboardWrite(page));
  expect(filtered[0].name).toBe('beta');
});
