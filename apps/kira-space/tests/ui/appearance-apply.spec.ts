import { defaultSettings } from '../support/appConstants';
import {
  expect,
  part,
  type Relaunch,
  studioTest,
  style,
  type UiLocator,
  type UiPage,
} from './fixtures';
import { connectFirst, createConnection } from './studio/support/connect';
import { mariadbCreateArgs, newConnectionControl } from './studio/support/connectionArgs';
import {
  DB_PATH,
  mariadbConnectionSummary,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
} from './studio/support/mariadbFixture';
import { openSettings } from './studio/support/settings';
import { expandRow, findRow, openRowMenu } from './studio/support/tree';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// A saved Appearance setting changes what real screens draw, not only the settings dialog.

type Appearance = Partial<typeof defaultSettings.appearance>;

/** Picks in the dialog, saves, then pushes the merged settings as the backend does. */
async function save(
  page: UiPage,
  appearance: Appearance,
  pick: () => Promise<void>,
): Promise<void> {
  await openSettings(page);
  await pick();
  await page.click('[data-testid="settings-save"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toHaveCount(0);
  await emitWailsEvent(page, IPC.settingsChanged, {
    ...defaultSettings,
    appearance: { ...defaultSettings.appearance, ...appearance },
  });
}

async function height(of: UiLocator): Promise<number> {
  return Math.round((await of.boundingBox())?.height ?? 0);
}

const fontSize = (of: UiLocator) => style(of, 'font-size');

const CONNECTION_ID = 'conn-appearance';
const FIXTURE = orderItemsFixture(CONNECTION_ID);

/** A connected MariaDB with its database expanded in the project tree. */
async function connected(relaunch: Relaunch): Promise<UiPage> {
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        mariadbCreateArgs('Appearance'),
        mariadbConnectionSummary(CONNECTION_ID, 'Appearance', 'amber'),
      ),
      ...FIXTURE.control,
    ],
    stream: FIXTURE.port,
  });
  await createConnection(page, 'mariadb', 'Appearance');
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  return page;
}

studioTest('row density and font size reach the tree and the data grid', async ({ relaunch }) => {
  const page = await connected(relaunch);
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();

  const treeRow = page.locator('[data-testid="tree-row"]').first();
  const treeLabel = treeRow.locator(part('tree-label'));
  const gridRow = page.locator('[data-testid="data-grid"] [data-testid="grid-row"]').first();
  const gridCell = gridRow.locator('[data-testid="grid-cell"]').first();
  await expect(gridCell).toBeVisible();
  expect(await height(treeRow)).toBe(28);
  expect(await height(gridRow)).toBe(28);
  expect(await fontSize(treeLabel)).toBe('12px');
  expect(await fontSize(gridCell)).toBe('12px');

  await save(page, { rowDensity: 'compact', fontSize: 16 }, async () => {
    await page.click('[data-testid="settings-appearance-rowDensity-compact"]');
    await page.fill('[data-testid="settings-font-size"]', '16');
  });

  await expect.poll(() => height(treeRow)).toBe(22);
  await expect.poll(() => height(gridRow)).toBe(22);
  await expect.poll(() => fontSize(treeLabel)).toBe('16px');
  await expect.poll(() => fontSize(gridCell)).toBe('16px');
});

studioTest('word wrap and font size reach the console editor', async ({ relaunch }) => {
  const page = await connected(relaunch);
  await openRowMenu(page, DB_PATH);
  await page.click('[data-testid="menu-item-open-console"]');
  const editor = page.locator('[data-testid="console-view"]');
  await editor.locator(part('editor-lines')).first().click();
  // One repeated word: the test host knows a wrapped row only as a prefix of its whole line.
  await page.keyboard.type('word '.repeat(60));
  await page.keyboard.press('Enter');

  const numbers = editor.locator(part('editor-line-numbers'));
  const top = async (line: RegExp) =>
    (await numbers.filter({ hasText: line }).boundingBox())?.y ?? Number.NaN;
  // How far the second line sits below the first: one row, or all the rows the first wraps into.
  const gap = async () => Math.round((await top(/^2$/)) - (await top(/^1$/)));
  await expect(numbers.filter({ hasText: /^2$/ })).toBeVisible();
  const wrapped = await gap();

  await save(page, { wordWrap: false }, () => page.click('[data-testid="settings-word-wrap"]'));
  await expect.poll(gap).toBeLessThan(wrapped);
  const row = await gap();
  expect(wrapped).toBeGreaterThanOrEqual(row * 2);

  await save(page, { wordWrap: false, fontSize: 16 }, () =>
    page.fill('[data-testid="settings-font-size"]', '16'),
  );
  await expect.poll(gap).toBeGreaterThan(row);
  const bigRow = await gap();

  await save(page, { wordWrap: true, fontSize: 16 }, () =>
    page.click('[data-testid="settings-word-wrap"]'),
  );
  await expect.poll(gap).toBeGreaterThanOrEqual(bigRow * 2);
});
