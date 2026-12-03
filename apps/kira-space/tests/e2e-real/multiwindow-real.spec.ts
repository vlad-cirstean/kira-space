import { expect, test } from './fixtures';
import { createConnection } from './support/connections';
import { installPassthrough } from './support/passthrough';
import { stubNativeDialogs } from './support/routes';
import {
  SQLITE_UNAVAILABLE_MESSAGE,
  type SqliteFixture,
  sqliteAvailable,
  startSqlite,
} from './support/sqlite';

// Two pages, two window keys, one server: a terminal started in one page streams only to it.
test('terminal output reaches only the page that owns the terminal', async ({ kira, browser }) => {
  const context = await browser.newContext({ viewport: { width: 1440, height: 960 } });
  const other = await context.newPage();
  await stubNativeDialogs(other);
  await other.goto(`${kira.baseURL}/?window=${crypto.randomUUID()}`);
  await other.waitForSelector('[data-testid="status-bar"]');

  const owner = kira.window;
  await owner.locator('[data-testid="mode-tab"][data-mode="automations"]').click();
  await owner.locator('[data-testid="automations-start-new"]').click();
  await expect(owner.locator('.xterm-rows')).toBeVisible();
  await owner.locator('.xterm-helper-textarea').focus();
  await owner.keyboard.type('echo only-mine-$((20+22))');
  await owner.keyboard.press('Enter');
  await expect(owner.locator('.xterm-rows')).toContainText('only-mine-42');

  await other.locator('[data-testid="mode-tab"][data-mode="automations"]').click();
  await expect(other.locator('.xterm-rows')).toHaveCount(0);
  await expect(other.locator('body')).not.toContainText('only-mine-42');
  await context.close();
});

let sqlite: SqliteFixture | null = null;

test.describe('tabs per window', () => {
  test.beforeAll(async () => {
    if (!(await sqliteAvailable())) {
      test.skip(true, SQLITE_UNAVAILABLE_MESSAGE);
      return;
    }
    sqlite = await startSqlite();
  });

  test.afterAll(async () => {
    await sqlite?.stop();
  });

  async function selectStudio(page: import('@playwright/test').Page): Promise<void> {
    await page.locator('[data-testid="mode-tab"][data-mode="studio"]').click();
  }

  async function openTable(
    page: import('@playwright/test').Page,
    tableName: string,
    opts: { connect: boolean },
  ): Promise<void> {
    const connRow = page
      .locator('[data-testid="tree-row"][data-kind="connection"]')
      .filter({ hasText: 'Real SQLite' });
    await expect(connRow).toBeVisible();

    if (opts.connect) {
      await connRow.click({ button: 'right' });
      await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
      await page.click('[data-testid="menu-item-connect"]');
    }
    await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
      timeout: 15_000,
    });

    await connRow.locator('[data-testid="tree-twisty"]').click();
    const dbRow = page.locator('[data-testid="tree-row"][data-path="database:main"]');
    await expect(dbRow).toBeVisible();
    await dbRow.locator('[data-testid="tree-twisty"]').click();

    const tableRow = page.locator(
      `[data-testid="tree-row"][data-path="database:main/table:${tableName}"]`,
    );
    await expect(tableRow).toBeVisible();
    await tableRow.dblclick();
    await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  }

  async function expectOnlyOwnTab(
    page: import('@playwright/test').Page,
    wantTitle: string,
  ): Promise<void> {
    await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
    await expect(page.locator('[data-testid="tab"] .tab-title')).toHaveText(wantTitle);
  }

  test('two windows, one backend: each keeps only its own tabs (P8 F6)', async ({
    kira,
    browser,
  }) => {
    if (!sqlite) throw new Error('sqlite fixture did not start');

    // Two pages on one real backend, each its own workbench; kira.window (the no-`?window=` "main" fallback) stays unused.
    const pageOne = await browser.newPage();
    const pageTwo = await browser.newPage();
    await installPassthrough(pageOne);
    await installPassthrough(pageTwo);
    await pageOne.goto(`${kira.baseURL}/?window=w-one`);
    await pageOne.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageOne);
    await pageTwo.goto(`${kira.baseURL}/?window=w-two`);
    await pageTwo.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageTwo);

    await createConnection(kira, { name: 'Real SQLite', kind: 'sqlite', database: sqlite.path });

    await pageOne.reload();
    await pageOne.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageOne);
    await pageTwo.reload();
    await pageTwo.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageTwo);

    // A different table per window: page one drives Connect; page two's connection state is already live.
    await openTable(pageOne, 'customers', { connect: true });
    await openTable(pageTwo, 'products', { connect: false });

    await expectOnlyOwnTab(pageOne, 'customers');
    await expectOnlyOwnTab(pageTwo, 'products');

    await pageOne.reload();
    await pageOne.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageOne);
    await pageTwo.reload();
    await pageTwo.waitForSelector('[data-testid="status-bar"]');
    await selectStudio(pageTwo);

    await expectOnlyOwnTab(pageOne, 'customers');
    await expectOnlyOwnTab(pageTwo, 'products');

    await pageOne.close();
    await pageTwo.close();
  });
});
