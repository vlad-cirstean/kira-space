import { DATA_OP } from '@shared/protocol/dataOps';
import type { ColumnDescriptor } from '@shared/protocol/page';
import { defaultSettings } from '../../../frontend/src/state/settingsDomain';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { connectAndExpand, connectionCreateArgs, openConsoleFromMenu } from './support/connect';
import { typeInto } from './support/editor';
import { editorText } from './support/editorText';
import {
  explainCalls,
  explainContract,
  explainFailureSnap,
  explainSnap,
} from './support/explainContract';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';

// An Explain press is one ConsoleService.Explain call; Go composes, runs and parses the EXPLAIN
// (queryplan). The mock answers it from the Go flow test's contract (dbflow
// console_explain_test.go, tests/contract/studio-console-explain.json), so the specs assert what
// the renderer shows for what Go returns, and what it sends (statements, threshold). The real run
// still goes through port data:execute.

const JOIN_SQL = 'SELECT count(*) FROM t JOIN c ON c.t_id = t.id WHERE cat > 3';

const APP_DEFAULT_THRESHOLD = defaultSettings.advanced.expensiveQueryRows;

function numberPage(column: string, value: string): LogicalPage {
  const columns: ColumnDescriptor[] = [
    {
      name: column,
      dataType: 'int8',
      typeClass: 'number',
      nullable: true,
      isPrimaryKey: false,
      generated: false,
    },
  ];
  return {
    kind: 'tabular',
    columns,
    rows: [[value]],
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

function runSnap(connectionId: string, sql: string, page: LogicalPage): PortSnapshot {
  return {
    op: DATA_OP.execute,
    payload: { connectionId, path: ORDER_ITEMS_PATH, statements: [sql] },
    response: { kind: 'execute', pages: [page] },
  };
}

test('Query console — Explain produces a plan result set', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-explain-pg';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Explain DB', 'green');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Explain DB', 'green'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = FIXTURE.port;

  const { window: page, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Explain DB', 'green');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();

  await typeInto(view, page, JOIN_SQL);
  // The ⇧⌘X chord, with focus in the editor, does what the Explain button does.
  await page.keyboard.press('Meta+Shift+X');

  const resultTab = view.locator('[data-testid="console-result-tab"]');
  await expect(resultTab).toHaveCount(1);
  await expect(resultTab.locator('.codicon-list-tree')).toBeVisible();

  const explainView = view.locator('[data-testid="explain-result-view"]');
  await expect(explainView).toBeVisible();
  // What the renderer shows is what Go returned: node labels and issue messages are Go text.
  const plan = explainContract('pg#flagged').plans[0];
  await expect(explainView.locator('[data-testid="explain-tree"]')).toContainText(plan.root.label);
  await expect(explainView.locator('[data-testid="explain-issues"]')).toContainText(
    plan.issues[0].message,
  );
  // The renderer sends the source statement; Go composes the EXPLAIN text.
  expect(explainCalls(control.log())).toMatchObject([
    { connectionId: CONNECTION_ID, statements: [JOIN_SQL] },
  ]);
});

test('Query console — the threshold flags a wide scan, and a higher threshold does not', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-explain-threshold';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Threshold DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Threshold DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = FIXTURE.port;

  const { window: page, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Threshold DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, JOIN_SQL);
  await page.click('[data-testid="console-explain"]');

  const plan = explainContract('pg#flagged').plans[0];
  const verdict = view.locator('[data-testid="explain-verdict"]');
  await expect(verdict).toContainText(`${plan.estimatedRowsRead} rows`);
  await expect(verdict).toHaveAttribute('data-over-threshold', 'true');
  await expect(view.locator('[data-testid="explain-issues"]')).toContainText(
    plan.issues.find((i) => i.code === 'wide-scan')?.message ?? '',
  );
  // The renderer's half of the threshold: the app default goes to Go in the call.
  expect(explainCalls(control.log())[0]?.thresholdRows).toBe(APP_DEFAULT_THRESHOLD);
});

test('Query console — a higher threshold does not flag the same plan', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-explain-threshold-hi';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Threshold Hi DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const HIGH_THRESHOLD_SETTINGS = {
    ...defaultSettings,
    advanced: { ...defaultSettings.advanced, expensiveQueryRows: 1_000_000 },
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.settingsGetAll, response: HIGH_THRESHOLD_SETTINGS },
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Threshold Hi DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#unflagged'),
  ];
  const PORT: PortSnapshot[] = FIXTURE.port;

  const { window: page, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Threshold Hi DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, JOIN_SQL);
  await page.click('[data-testid="console-explain"]');

  const plan = explainContract('pg#unflagged').plans[0];
  const verdict = view.locator('[data-testid="explain-verdict"]');
  await expect(verdict).toContainText(`${plan.estimatedRowsRead} rows`);
  await expect(verdict).toHaveAttribute('data-over-threshold', 'false');
  expect(plan.issues.map((i) => i.code)).not.toContain('wide-scan');
  expect(explainCalls(control.log())[0]?.thresholdRows).toBe(1_000_000);
});

test('Query console — Raw is one toggle away', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-explain-raw';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Raw DB', 'blue');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Raw DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = FIXTURE.port;

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Raw DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, JOIN_SQL);
  await page.click('[data-testid="console-explain"]');

  await expect(view.locator('[data-testid="explain-raw"]')).toHaveCount(0);
  await page.click('[data-testid="explain-raw-toggle"]');
  const raw = view.locator('[data-testid="explain-raw"]');
  await expect(raw).toBeVisible();
  // `plan.raw` is the server's own text verbatim, never re-formatted. ExplainResultView's own host
  // is MonacoHost — same host the console's query editor above it uses, both read through the
  // identical `editorText()` helper.
  const expectedRaw = explainContract('pg#flagged').plans[0].raw ?? '';
  expect(expectedRaw).not.toBe('');
  await expect
    .poll(async () => (await editorText(raw)).replace(/\s+/g, ''))
    .toBe(expectedRaw.replace(/\s+/g, ''));
});

test('Query console — not explainable (an UPDATE) disables the button', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-explain-update';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Update DB', 'red');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Update DB', 'red'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];

  const { window: page, control } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page, 'Update DB', 'red');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');

  // The button never disappears (SELECT/WITH-only is a per-statement state, not a
  // per-console capability) — it refuses this one statement. An empty console has no
  // statement at the cursor at all, so a SELECT is typed first to prove the button starts enabled
  // before the UPDATE below disables it.
  await typeInto(view, page, JOIN_SQL);
  await expect(view.locator('[data-testid="console-explain"]')).toBeEnabled();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+A' : 'Control+A');
  await page.keyboard.press('Delete');
  await typeInto(view, page, 'UPDATE t SET cat = 1 WHERE id = 1');
  await expect(view.locator('[data-testid="console-explain"]')).toBeDisabled();
  expect(explainCalls(control.log())).toHaveLength(0);
});

test('Query console — auto-explain warns and still runs the query', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-auto-explain';
  const CONNECTION_SUMMARY = {
    ...postgresConnectionSummary(CONNECTION_ID, 'Auto DB', 'amber'),
    autoExplain: true,
  };
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const RUN_SQL = 'SELECT * FROM t';
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Auto DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    runSnap(CONNECTION_ID, RUN_SQL, numberPage('id', '1')),
  ];

  const { window: page, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Auto DB', 'amber', { autoExplain: true });
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, RUN_SQL);
  await page.click('[data-testid="console-run-statement"]');

  const strip = view.locator('[data-testid="console-auto-explain"]');
  await expect(strip).toBeVisible();
  const flagged = explainContract('pg#flagged').plans[0];
  await expect(strip).toContainText(`${flagged.estimatedRowsRead} rows`);
  expect(explainCalls(control.log())).toMatchObject([
    { connectionId: CONNECTION_ID, statements: [RUN_SQL], thresholdRows: APP_DEFAULT_THRESHOLD },
  ]);
  // D19 rule 5: warn, never block — the real run's own result set is still present.
  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(1);
  await expect(view.locator('[data-testid="console-results"]')).toBeVisible();

  // The "Show plan" action pushes the already-parsed plan — no second EXPLAIN round trip.
  await page.click('[data-testid="console-auto-explain-show-plan"]');
  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(2);
  await expect(view.locator('[data-testid="explain-result-view"]')).toBeVisible();
});

// P12 round 1 finding #7: loading a saved query writes the new text via setText(), which goes
// through MonacoHost's external-sync path — the one path that deliberately never re-emits
// update:doc, the only event onDocChange (the sole place that used to reset this strip) ever saw.
test('Query console — loading a saved query clears a stale auto-explain warning', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-auto-explain-stale';
  const CONNECTION_SUMMARY = {
    ...postgresConnectionSummary(CONNECTION_ID, 'Stale DB', 'amber'),
    autoExplain: true,
  };
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const RUN_SQL = 'SELECT * FROM t';
  const SAVED_QUERY = {
    kind: 'console' as const,
    id: 'saved-query-stale-1',
    connectionId: CONNECTION_ID,
    path: ORDER_ITEMS_PATH,
    name: 'Other query',
    pinned: false,
    createdAt: '2026-01-01T00:00:00.000Z',
    usedAt: null,
    body: { text: 'SELECT 1;' },
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Stale DB', 'amber'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    {
      channel: IPC.queriesListConsole,
      args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH },
      response: [SAVED_QUERY],
    },
    { channel: IPC.queriesTouch, args: { id: SAVED_QUERY.id }, response: undefined },
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    runSnap(CONNECTION_ID, RUN_SQL, numberPage('id', '1')),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Stale DB', 'amber', { autoExplain: true });
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, RUN_SQL);
  await page.click('[data-testid="console-run-statement"]');

  const strip = view.locator('[data-testid="console-auto-explain"]');
  await expect(strip).toBeVisible();

  await page.click('[data-testid="console-saved-toggle"]');
  await page.locator('[data-testid="console-saved-entry"]', { hasText: 'Other query' }).click();

  await expect.poll(() => editorText(view)).toContain('SELECT 1;');
  await expect(strip).toHaveCount(0);
});

test('Query console — auto-explain off issues one execute call, not two', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-auto-explain-off';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'No Auto DB', 'cyan');
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const RUN_SQL = 'SELECT * FROM t';
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('No Auto DB', 'cyan'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    runSnap(CONNECTION_ID, RUN_SQL, numberPage('id', '1')),
  ];

  const { window: page, stream, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'No Auto DB', 'cyan');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, RUN_SQL);
  await page.click('[data-testid="console-run-statement"]');

  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(1);
  await expect(view.locator('[data-testid="console-auto-explain"]')).toHaveCount(0);
  const ops = await stream.ops();
  expect(ops.filter((o) => o.op === DATA_OP.execute)).toHaveLength(1);
  expect(explainCalls(control.log())).toHaveLength(0);
});

test('Query console — a failed EXPLAIN does not fail the real run', async ({ relaunch }) => {
  const CONNECTION_ID = 'conn-console-auto-explain-fail';
  const CONNECTION_SUMMARY = {
    ...postgresConnectionSummary(CONNECTION_ID, 'Fail DB', 'magenta'),
    autoExplain: true,
  };
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const RUN_SQL = 'SELECT * FROM t';
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Fail DB', 'magenta'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainFailureSnap('the planner refused this statement'),
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    runSnap(CONNECTION_ID, RUN_SQL, numberPage('id', '1')),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Fail DB', 'magenta', { autoExplain: true });
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, RUN_SQL);
  await page.click('[data-testid="console-run-statement"]');

  // D19 rule 6: a failed EXPLAIN is swallowed for this path — no strip, and the real run's own
  // result set (from the second, unrelated snapshot) still comes through normally.
  await expect(view.locator('[data-testid="console-auto-explain"]')).toHaveCount(0);
  await expect(view.locator('[data-testid="console-error"]')).toHaveCount(0);
  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(1);
});

test('Query console — the connection’s own threshold beats the app default and the verdict names it', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-explain-threshold-own';
  const CONNECTION_SUMMARY = {
    ...postgresConnectionSummary(CONNECTION_ID, 'Threshold Own DB', 'blue'),
    explainThresholdRows: 100_000,
  };
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const HIGH_THRESHOLD_SETTINGS = {
    ...defaultSettings,
    advanced: { ...defaultSettings.advanced, expensiveQueryRows: 1_000_000 },
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.settingsGetAll, response: HIGH_THRESHOLD_SETTINGS },
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Threshold Own DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('pg#flagged'),
  ];
  const PORT: PortSnapshot[] = FIXTURE.port;

  const { window: page, control } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Threshold Own DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, JOIN_SQL);
  await page.click('[data-testid="console-explain"]');

  const verdict = view.locator('[data-testid="explain-verdict"]');
  await expect(verdict).toContainText(
    `${explainContract('pg#flagged').plans[0].estimatedRowsRead} rows`,
  );
  await expect(verdict).toContainText('100,000');
  await expect(verdict).toHaveAttribute('data-over-threshold', 'true');
  // The connection's own threshold, not the app default, is what the renderer sends to Go.
  expect(explainCalls(control.log())[0]?.thresholdRows).toBe(100_000);
});

// Go reports a plan too large to parse as `truncated` (the flow test's `truncated` key).
test('Query console — a too-large plan says so for Explain and for auto-explain', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-console-explain-truncated';
  const CONNECTION_SUMMARY = {
    ...postgresConnectionSummary(CONNECTION_ID, 'Truncated DB', 'blue'),
    autoExplain: true,
  };
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const RUN_SQL = 'SELECT * FROM t';
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Truncated DB', 'blue'),
      response: CONNECTION_SUMMARY,
    },
    ...FIXTURE.control,
    explainSnap('truncated'),
  ];
  const PORT: PortSnapshot[] = [
    ...FIXTURE.port,
    runSnap(CONNECTION_ID, RUN_SQL, numberPage('id', '1')),
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Truncated DB', 'blue', { autoExplain: true });
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, RUN_SQL);

  // Auto-explain: the strip says the plan could not be checked, and the real run still happens.
  await page.click('[data-testid="console-run-statement"]');
  await expect(view.locator('[data-testid="console-auto-explain"]')).toContainText(
    'too large to check',
  );
  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(1);

  // Manual Explain: the reason is the renderer's own wording, no plan result is added.
  await page.click('[data-testid="console-explain"]');
  await expect(view.locator('[data-testid="console-explain-error"]')).toContainText(
    'too large to display',
  );
  await expect(view.locator('[data-testid="console-result-tab"]')).toHaveCount(1);
});
