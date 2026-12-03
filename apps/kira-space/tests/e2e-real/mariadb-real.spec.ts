import type { Page } from '@playwright/test';
import { assertTooltipShows } from '../ui/studio/support/tooltip';
import { expect, test } from './fixtures';
import { createConnection } from './support/connections';
import { type KafkaFixture, startKafka } from './support/kafka';
import {
  isDockerAvailable as isMariadbDockerAvailable,
  DOCKER_UNAVAILABLE_MESSAGE as MARIADB_DOCKER_UNAVAILABLE_MESSAGE,
  type MariaFixture,
  startMariadb,
} from './support/mariadb';
import { installPassthrough } from './support/passthrough';

test.use({ startMode: 'studio' });

// The second test proves two Go-native kinds (MariaDB and Kafka) coexist in one session and keep
// serving real reads across a `page.reload()`; this is covered nowhere else.

let maria: MariaFixture | null = null;
let kafka: KafkaFixture | null = null;

test.beforeAll(async () => {
  // Container pull/start plus the 1M-row seed outlast the 60 s default (postgres took 57 s here).
  test.setTimeout(240_000);
  if (!(await isMariadbDockerAvailable())) {
    test.skip(true, MARIADB_DOCKER_UNAVAILABLE_MESSAGE);
    return;
  }
  maria = await startMariadb({ seedBigTable: true });
  kafka = await startKafka();
});

test.afterAll(async () => {
  await maria?.stop();
  await kafka?.stop();
});

async function firstGutterNumber(page: Page): Promise<string> {
  return (await page.locator('[data-testid="grid-gutter-cell"]').first().innerText()).trim();
}

// Steps 5-10 of C1b's own checklist: the native half.
test('C1b: real MariaDB (native), end to end, keyset paging over big_rows', async ({
  kira,
  consoleErrors,
}) => {
  if (!maria) throw new Error('mariadb fixture did not start');
  const { window: page } = kira;
  await installPassthrough(page);

  await createConnection(kira, {
    name: 'Real MariaDB',
    kind: 'mariadb',
    host: maria.config.host ?? '',
    port: maria.config.port,
    database: maria.config.database ?? '',
    username: maria.config.username ?? '',
    password: maria.config.password ?? '',
  });

  // §5: the same non-idempotent optimistic-update finding E1/E2 already work around.
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const mariaRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Real MariaDB' });
  await expect(mariaRow).toBeVisible();
  await mariaRow.click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await page.click('[data-testid="menu-item-connect"]');

  // Step 6: the real Go-native adapter's own server-version handshake, not a canned one.
  // P104 §6: the status-dot hint moved off `data-kira-tip` onto the real Tooltip system.
  const mariaStatusDot = mariaRow.locator('.status-dot');
  await expect(mariaStatusDot).toHaveAttribute('data-status', 'connected', { timeout: 15_000 });
  await assertTooltipShows(page, mariaStatusDot, /^MariaDB \d+\./);

  // Step 7: tree expands straight to relations — MariaDB has no schema level, unlike Postgres's
  // database -> schema -> relation depth.
  await mariaRow.locator('[data-testid="tree-twisty"]').click();
  const dbRow = page.locator('[data-testid="tree-row"][data-path="database:kira_test"]');
  await expect(dbRow).toBeVisible();
  await dbRow.locator('[data-testid="tree-twisty"]').click();

  const orderItemsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/table:order_items"]',
  );
  await expect(orderItemsRow).toBeVisible();

  await orderItemsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3, { timeout: 10_000 });
  const firstIdCell = page.locator(
    '[data-testid="data-grid"] .grid-canvas [data-testid="grid-row"][data-row="0"] [data-testid="grid-cell"][data-column="id"]',
  );
  await expect(firstIdCell).toHaveText('1');

  const bigRowsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/table:big_rows"]',
  );
  await expect(bigRowsRow).toBeVisible();
  await bigRowsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('1');
  await expect
    .poll(() => page.locator('[data-testid="pager"]').getAttribute('data-pagination'))
    .toBe('keyset');

  await page.click('[data-testid="pager-next"]');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('101');
  await page.click('[data-testid="pager-prev"]');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('1');

  expect(consoleErrors).toEqual([]);
});

test('two native kinds in one session: both survive a reload and serve a real read afterwards', async ({
  kira,
  consoleErrors,
}) => {
  if (!maria) throw new Error('mariadb fixture did not start');
  if (!kafka) throw new Error('kafka fixture did not start');
  const { window: page } = kira;
  await installPassthrough(page);

  await createConnection(kira, {
    name: 'Survive MariaDB',
    kind: 'mariadb',
    host: maria.config.host ?? '',
    port: maria.config.port,
    database: maria.config.database ?? '',
    username: maria.config.username ?? '',
    password: maria.config.password ?? '',
  });
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const mariaRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Survive MariaDB' });
  await mariaRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(mariaRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 15_000,
  });

  await createConnection(kira, {
    name: 'Survive Kafka',
    kind: 'kafka',
    host: kafka.host,
    port: kafka.port,
  });
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const kafkaRow = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Survive Kafka' });
  await kafkaRow.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(kafkaRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 15_000,
  });

  // Both connections are live in one session — the reload below is the actual point of the test:
  // both survive it and both still serve a real read afterwards.
  await page.reload();
  await page.waitForSelector('[data-testid="status-bar"]');

  const mariaRowFinal = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Survive MariaDB' });
  await expect(mariaRowFinal.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 15_000,
  });
  const kafkaRowFinal = page
    .locator('[data-testid="tree-row"][data-kind="connection"]')
    .filter({ hasText: 'Survive Kafka' });
  await expect(kafkaRowFinal.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 15_000,
  });

  await mariaRowFinal.locator('[data-testid="tree-twisty"]').click();
  const mariaDbRow = page.locator('[data-testid="tree-row"][data-path="database:kira_test"]');
  await expect(mariaDbRow).toBeVisible({ timeout: 10_000 });
  await mariaDbRow.locator('[data-testid="tree-twisty"]').click();
  const regionsRow = page.locator(
    '[data-testid="tree-row"][data-path="database:kira_test/table:regions"]',
  );
  await expect(regionsRow).toBeVisible({ timeout: 10_000 });
  await regionsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible({ timeout: 10_000 });
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({ timeout: 10_000 });

  await kafkaRowFinal.locator('[data-testid="tree-twisty"]').click();
  const ordersTopicRowFinal = page.locator('[data-testid="tree-row"][data-path="topic:orders"]');
  await expect(ordersTopicRowFinal).toBeVisible({ timeout: 10_000 });
  await ordersTopicRowFinal.dblclick();
  const streamViewFinal = page.locator('[data-testid="stream-view"][data-path="topic:orders"]');
  await expect(streamViewFinal).toBeVisible({ timeout: 10_000 });
  await expect(streamViewFinal.locator('[data-testid="stream-row"]').first()).toBeVisible({
    timeout: 10_000,
  });

  expect(consoleErrors).toEqual([]);
});
