import type { Page } from '@playwright/test';
import { assertTooltipShows } from '../ui/studio/support/tooltip';
import { expect, test } from './fixtures';
import { createConnection } from './support/connections';
import { installPassthrough } from './support/passthrough';
import {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
  type PgFixture,
  startPostgres,
} from './support/postgres';

test.use({ startMode: 'studio' });

// The network-adapter counterpart to E1's file-based anchor.

let pg: PgFixture | null = null;

test.beforeAll(async () => {
  // Container pull/start plus the 1M-row seed outlast the 60 s default (postgres took 57 s here).
  test.setTimeout(240_000);
  if (!(await isDockerAvailable())) {
    test.skip(true, DOCKER_UNAVAILABLE_MESSAGE);
    return;
  }
  pg = await startPostgres({ seedBigTable: true });
});

test.afterAll(async () => {
  await pg?.stop();
});

test('real Postgres container round-trips through the real Go bridge', async ({
  kira,
  consoleErrors,
}) => {
  if (!pg) throw new Error('postgres fixture did not start');
  const { window: page } = kira;

  // No dialogs used in this scenario, but installed for the same reason E1 installs it with an
  // empty allowlist — proves the passthrough route stays out of the way when nothing needs faking.
  await installPassthrough(page);

  await createConnection(kira, {
    name: 'Real Postgres',
    kind: 'postgres',
    host: pg.config.host ?? '',
    port: pg.config.port,
    database: pg.config.database ?? '',
    username: pg.config.username ?? '',
    password: pg.config.password ?? '',
  });

  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const connRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Real Postgres' });
  await expect(connRow).toBeVisible();
  await connRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-connect"]');

  // The real adapter's own server-version handshake, not a canned one.
  const statusDot = connRow.locator('.status-dot');
  await expect(statusDot).toHaveAttribute('data-status', 'connected', { timeout: 15_000 });
  // P104 §6: the status-dot hint moved off `data-kira-tip` onto the real Tooltip system.
  await assertTooltipShows(page, statusDot, /^PostgreSQL \d+\./);

  await connRow.locator('[data-testid="tree-twisty"]').click();
  const dbRow = page.locator('[data-testid="tree-row"][data-path="database:kira_test"]');
  await expect(dbRow).toBeVisible();
  await dbRow.locator('[data-testid="tree-twisty"]').click();
  const schemaRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/schema:app"]',
  );
  await expect(schemaRow).toBeVisible();
  await schemaRow.locator('[data-testid="tree-twisty"]').click();

  const orderItemsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/schema:app/table:order_items"]',
  );
  await expect(orderItemsRow).toBeVisible();
  await orderItemsRow.dblclick();

  // A real DATA_OP page over the bulk WebSocket stream, through bridge/port.ts's decodeFrame —
  // real rows from 0001_seed.sql, not a canned fixture.
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });
  const firstIdCell = page.locator(
    '[data-testid="data-grid"] .grid-canvas [data-testid="grid-row"][data-row="0"] [data-testid="grid-cell"][data-column="id"]',
  );
  await expect(firstIdCell).toHaveText('1');

  expect(consoleErrors).toEqual([]);
});

async function firstGutterNumber(page: Page): Promise<string> {
  return (await page.locator('[data-testid="grid-gutter-cell"]').first().innerText()).trim();
}

test('real Postgres: keyset paging over app.big_rows, forward then back', async ({
  kira,
  consoleErrors,
}) => {
  if (!pg) throw new Error('postgres fixture did not start');
  const { window: page } = kira;
  await installPassthrough(page);

  await createConnection(kira, {
    name: 'Real Postgres Paging',
    kind: 'postgres',
    host: pg.config.host ?? '',
    port: pg.config.port,
    database: pg.config.database ?? '',
    username: pg.config.username ?? '',
    password: pg.config.password ?? '',
  });
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const connRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Real Postgres Paging' });
  await connRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 15_000,
  });

  await connRow.locator('[data-testid="tree-twisty"]').click();
  await page
    .locator('[data-testid="tree-row"][data-path="database:kira_test"] [data-testid="tree-twisty"]')
    .click();
  await page
    .locator(
      '[data-testid="tree-row"][data-path="database:kira_test/schema:app"] [data-testid="tree-twisty"]',
    )
    .click();
  const bigRowsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/schema:app/table:big_rows"]',
  );
  await expect(bigRowsRow).toBeVisible();
  await bigRowsRow.dblclick();

  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('1');

  // A `nextToken`/`prevToken` pair, not an offset — BuildKeysetPosition against a real 1M-row
  // table with an id-PK default sort.
  await expect
    .poll(() => page.locator('[data-testid="pager"]').getAttribute('data-pagination'))
    .toBe('keyset');

  await page.click('[data-testid="pager-next"]');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('101');

  await page.click('[data-testid="pager-prev"]');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('1');

  expect(consoleErrors).toEqual([]);
});
