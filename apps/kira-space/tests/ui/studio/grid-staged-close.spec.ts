import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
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
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: [...FIXTURE.port, executeAt('BEGIN', 'open'), executeAt('ROLLBACK', 'idle')],
  });
  await connectAndExpand(page, 'Close DB', 'green');
  await openConsoleFromMenu(page, COMPOSITE_PK_PATH);
  const view = page.locator('[data-testid="console-view"]');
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
  await expect
    .poll(
      async () =>
        (await stream.ops()).filter(
          (o) => o.op === DATA_OP.execute && JSON.stringify(o.payload).includes('"ROLLBACK"'),
        ).length,
    )
    .toBe(1);
});

test('closing a console tab after a script that failed past its BEGIN asks, and confirm rolls back', async ({
  relaunch,
}) => {
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: [
      ...FIXTURE.port,
      {
        op: DATA_OP.execute,
        payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements: MIGRATION },
        error: MIGRATION_ERROR,
      },
      executeAt('ROLLBACK', 'idle'),
    ],
  });
  await connectAndExpand(page, 'Close DB', 'green');
  await openConsoleFromMenu(page, COMPOSITE_PK_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, MIGRATION.join(';\n'), { paste: true });
  await page.click('[data-testid="console-run-all"]');
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.execute).length)
    .toBe(1);
  await expect(page.locator('[data-testid="console-stop"]')).toBeDisabled();

  await tabClose(page, 'console').click();
  await expect(page.locator('[data-testid="confirm-dialog"]')).toBeVisible();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(tabClose(page, 'console')).toHaveCount(0);
  await expect
    .poll(
      async () =>
        (await stream.ops()).filter(
          (o) => o.op === DATA_OP.execute && JSON.stringify(o.payload).includes('"ROLLBACK"'),
        ).length,
    )
    .toBe(1);
});

// The close cancels the run after its BEGIN with the transaction open; the rollback goes out
// without a prompt.
test('closing a console tab mid-run still rolls back the transaction the run opened', async ({
  relaunch,
}) => {
  const script = ['BEGIN', 'INSERT INTO app.t VALUES (1)', 'SELECT pg_sleep(60)'];
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: [
      ...FIXTURE.port,
      {
        op: DATA_OP.execute,
        payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements: script },
        error: {
          code: 'E_CANCELLED',
          message: 'cancelled',
          details: JSON.stringify({ statementIndex: 2, inTransaction: true }),
        },
        untilCancel: true,
      },
      executeAt('ROLLBACK', 'idle'),
    ],
  });
  await connectAndExpand(page, 'Close DB', 'green');
  await openConsoleFromMenu(page, COMPOSITE_PK_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, script.join(';\n'), { paste: true });
  await page.click('[data-testid="console-run-all"]');
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.execute).length)
    .toBe(1);

  await tabClose(page, 'console').click();
  await expect(tabClose(page, 'console')).toHaveCount(0);
  await expect(page.locator('[data-testid="confirm-dialog"]')).toHaveCount(0);
  await expect
    .poll(
      async () =>
        (await stream.ops()).filter(
          (o) => o.op === DATA_OP.execute && JSON.stringify(o.payload).includes('"ROLLBACK"'),
        ).length,
    )
    .toBe(1);
});

// Stop ends only the wait. The late reply says the BEGIN stayed open, so closing asks.
test('a stopped script that left a transaction open still asks, and confirm rolls it back', async ({
  relaunch,
}) => {
  const script = ['BEGIN', 'UPDATE app.t SET a = 1', 'SELECT pg_sleep(60)'];
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: [
      ...FIXTURE.port,
      {
        op: DATA_OP.execute,
        payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, statements: script },
        error: {
          code: 'E_CANCELLED',
          message: 'cancelled',
          details: JSON.stringify({ statementIndex: 2, inTransaction: true }),
        },
        untilCancel: true,
      },
      executeAt('ROLLBACK', 'idle'),
    ],
  });
  await connectAndExpand(page, 'Close DB', 'green');
  await openConsoleFromMenu(page, COMPOSITE_PK_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, script.join(';\n'), { paste: true });
  await page.click('[data-testid="console-run-all"]');
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.execute).length)
    .toBe(1);
  await page.click('[data-testid="console-stop"]');
  await expect(page.locator('[data-testid="console-stop"]')).toBeDisabled();

  await tabClose(page, 'console').click();
  await expect(page.locator('[data-testid="confirm-dialog"]')).toBeVisible();
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(tabClose(page, 'console')).toHaveCount(0);
  await expect
    .poll(
      async () =>
        (await stream.ops()).filter(
          (o) => o.op === DATA_OP.execute && JSON.stringify(o.payload).includes('"ROLLBACK"'),
        ).length,
    )
    .toBe(1);
});
