import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, type Relaunch, studioTest as test, type UiPage } from '../fixtures';
import { contract } from '../support/contract';
import { connectAndExpand, connectionCreateArgs, openConsoleFromMenu } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { typeInto } from './support/editor';
import { gridCell } from './support/grid';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

// Decision 8: closing a tab holding staged grid edits or an open console transaction asks first;
// Cancel keeps both.

const CONNECTION_ID = 'conn-staged-close';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Close DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'Close DB', 'green'),
  ),
  ...FIXTURE.control,
];

const MIGRATION = contract<string[]>('studio-console-script', 'pg#migration');
const MIGRATION_ERROR = contract<{ code: string; message: string; details: string }>(
  'studio-console-script',
  'pg#migrationError',
);

const executeAt = (statement: string, transaction: 'idle' | 'open'): PortSnapshot => ({
  op: DATA_OP.execute,
  payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements: [statement] },
  response: { kind: 'execute', pages: [], transaction },
});

const tabClose = (page: UiPage, kind: string) =>
  page.locator(`[data-testid="tab"][data-tab-kind="${kind}"] [data-testid="tab-close"]`);

const cancelledRun = (statements: string[]): PortSnapshot & { untilCancel: boolean } => ({
  op: DATA_OP.execute,
  payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements },
  error: {
    code: 'E_CANCELLED',
    message: 'cancelled',
    details: JSON.stringify({ statementIndex: 2, inTransaction: true }),
  },
  untilCancel: true,
});

/** A console of the connection, answered by `port`. */
async function openConsole(relaunch: Relaunch, port: PortSnapshot[]) {
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: port });
  await connectAndExpand(page, 'Close DB', 'green');
  await openConsoleFromMenu(page, COMPOSITE_PK_PATH);
  return { page, stream, view: page.locator('[data-testid="console-view"]') };
}

type Console = Awaited<ReturnType<typeof openConsole>>;

const executes = async (stream: Console['stream']) =>
  (await stream.ops()).filter((o) => o.op === DATA_OP.execute);

/** Runs the whole script and waits for its one request. */
async function runScript(
  page: UiPage,
  view: Console['view'],
  stream: Console['stream'],
  script: string[],
) {
  await typeInto(view, page, script.join(';\n'), { paste: true });
  await page.click('[data-testid="console-run-all"]');
  await expect.poll(async () => (await executes(stream)).length).toBe(1);
}

async function expectRollback(stream: Console['stream']) {
  const rollbacks = async () =>
    (await executes(stream)).filter((o) => JSON.stringify(o.payload).includes('"ROLLBACK"')).length;
  await expect.poll(rollbacks).toBe(1);
}

/** Closing the console tab asks; confirming closes it. */
async function confirmConsoleClose(page: UiPage) {
  await tabClose(page, 'console').click();
  await expect(page.locator('[data-testid="confirm-dialog"]')).toBeVisible();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(tabClose(page, 'console')).toHaveCount(0);
}

test('closing a grid tab with staged edits asks, and cancel keeps them', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page, 'Close DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('staged');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');

  await tabClose(page, 'data').click();
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-close"]');
  await expect(dialog).toHaveCount(0);
  await expect(tabClose(page, 'data')).toHaveCount(1);
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');

  await tabClose(page, 'data').click();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(tabClose(page, 'data')).toHaveCount(0);
});

test('closing a console tab with an open transaction asks, and confirm rolls it back', async ({
  relaunch,
}) => {
  const { page, stream, view } = await openConsole(relaunch, [
    ...FIXTURE.port,
    executeAt('BEGIN', 'open'),
    executeAt('ROLLBACK', 'idle'),
  ]);
  await typeInto(view, page, 'BEGIN;');
  await page.click('[data-testid="console-run-statement"]');
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.execute).length)
    .toBe(1);
  await expect(page.locator('[data-testid="console-stop"]')).toBeDisabled();

  await tabClose(page, 'console').click();
  const dialog = page.locator('[data-testid="confirm-dialog"]');
  await expect(dialog).toBeVisible();
  await page.click('[data-testid="confirm-dialog-close"]');
  await expect(tabClose(page, 'console')).toHaveCount(1);

  await tabClose(page, 'console').click();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(tabClose(page, 'console')).toHaveCount(0);
  await expectRollback(stream);
});

test('closing a console tab after a script that failed past its BEGIN asks, and confirm rolls back', async ({
  relaunch,
}) => {
  const { page, stream, view } = await openConsole(relaunch, [
    ...FIXTURE.port,
    {
      op: DATA_OP.execute,
      payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements: MIGRATION },
      error: MIGRATION_ERROR,
    },
    executeAt('ROLLBACK', 'idle'),
  ]);
  await runScript(page, view, stream, MIGRATION);
  await expect(page.locator('[data-testid="console-stop"]')).toBeDisabled();

  await confirmConsoleClose(page);
  await expectRollback(stream);
});

// The close cancels the run after its BEGIN with the transaction open; the rollback goes out
// without a prompt.
test('closing a console tab mid-run still rolls back the transaction the run opened', async ({
  relaunch,
}) => {
  const script = ['BEGIN', 'INSERT INTO app.t VALUES (1)', 'SELECT pg_sleep(60)'];
  const { page, stream, view } = await openConsole(relaunch, [
    ...FIXTURE.port,
    cancelledRun(script),
    executeAt('ROLLBACK', 'idle'),
  ]);
  await runScript(page, view, stream, script);

  await tabClose(page, 'console').click();
  await expect(tabClose(page, 'console')).toHaveCount(0);
  await expect(page.locator('[data-testid="confirm-dialog"]')).toHaveCount(0);
  await expectRollback(stream);
});

// Stop ends only the wait. The late reply says the BEGIN stayed open, so closing asks.
test('a stopped script that left a transaction open still asks, and confirm rolls it back', async ({
  relaunch,
}) => {
  const script = ['BEGIN', 'UPDATE app.t SET a = 1', 'SELECT pg_sleep(60)'];
  const { page, stream, view } = await openConsole(relaunch, [
    ...FIXTURE.port,
    cancelledRun(script),
    executeAt('ROLLBACK', 'idle'),
  ]);
  await runScript(page, view, stream, script);
  await page.click('[data-testid="console-stop"]');
  await expect(page.locator('[data-testid="console-stop"]')).toBeDisabled();

  await confirmConsoleClose(page);
  await expectRollback(stream);
});
