import { assertTooltipShows } from '../ui/studio/support/tooltip';
import { expect, test } from './fixtures';
import { createConnection } from './support/connections';
import { installPassthrough } from './support/passthrough';
import {
  SQLITE_UNAVAILABLE_MESSAGE,
  type SqliteFixture,
  sqliteAvailable,
  startSqlite,
} from './support/sqlite';

test.use({ startMode: 'studio' });

let sqlite: SqliteFixture | null = null;

test.beforeAll(async () => {
  if (!(await sqliteAvailable())) {
    test.skip(true, SQLITE_UNAVAILABLE_MESSAGE);
    return;
  }
  // Skipping the big_rows seed here would trade this spec's own real backend for a real error it
  // isn't trying to assert.
  sqlite = await startSqlite();
});

test.afterAll(async () => {
  await sqlite?.stop();
});

test('real backend through a plain browser tab: connect, tree, rows', async ({
  kira,
  consoleErrors,
}) => {
  if (!sqlite) throw new Error('sqlite fixture did not start');
  const { window: page } = kira;

  // SQLite needs no dialog and no network credentials — an empty allowlist still exercises the
  // passthrough route for real, proving it stays out of the way when a spec has nothing to fake.
  await installPassthrough(page);

  await createConnection(kira, { name: 'Real SQLite', kind: 'sqlite', database: sqlite.path });

  // A reload re-hydrates from a plain `ConnectionsService.List` call — real backend state, not a UI
  // row count the harness itself can make non-deterministic — which shows exactly one row.
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const connRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Real SQLite' });
  await expect(connRow).toBeVisible();
  await connRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-connect"]');

  // The real adapter's own version string, not a canned one.
  // P104 §6: the status-dot hint moved off `data-kira-tip` onto the real Tooltip system.
  const statusDot = connRow.locator('.status-dot');
  await expect(statusDot).toHaveAttribute('data-status', 'connected', { timeout: 15_000 });
  await assertTooltipShows(page, statusDot, /^SQLite 3\./);

  await connRow.locator('[data-testid="tree-twisty"]').click();
  const dbRow = page.locator('[data-testid="tree-row"][data-path="database:main"]');
  await expect(dbRow).toBeVisible();
  await dbRow.locator('[data-testid="tree-twisty"]').click();

  const orderItemsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:main/table:order_items"]',
  );
  await expect(orderItemsRow).toBeVisible();
  await orderItemsRow.dblclick();

  // A real DATA_OP page over the bulk WebSocket stream, through bridge/port.ts's decodeFrame.
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });
  const firstIdCell = page.locator(
    '[data-testid="data-grid"] .grid-canvas [data-testid="grid-row"][data-row="0"] [data-testid="grid-cell"][data-column="id"]',
  );
  await expect(firstIdCell).toHaveText('1');

  // The named symptom ("engine connecting" forever) turning `ok` is the single clearest signal the
  // whole stack — bridge/port.ts's Stream and the Go stream — is wired, not stubbed.
  expect(consoleErrors).toEqual([]);
});
