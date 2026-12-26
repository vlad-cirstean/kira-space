import { expect, studioTest as test } from '../../ui/fixtures';
import { connectAndExpand } from '../../ui/studio/support/connect';
import { newConnectionControl, postgresCreateArgs } from '../../ui/studio/support/connectionArgs';
import { editorText } from '../../ui/studio/support/editorText';
import { gridCellSelector } from '../../ui/studio/support/grid';
import {
  APP_PATH,
  BIG_ROWS_META,
  BIG_ROWS_PATH,
  bigRowsFixture,
  connectAndExpandControl,
  postgresConnectionSummary,
  WIDE_TABLE_PATH,
} from '../../ui/studio/support/postgresFixture';
import { findRow, openRowMenu } from '../../ui/studio/support/tree';
import { wideTableRead } from '../../ui/studio/support/wideTable';
import { IPC } from '../../ui/support/ipcChannels';
import { stats, timed } from './timing';

const CONNECTION_ID = 'conn-budgets';
const SAMPLES = 40;

const CONTROL = [
  ...newConnectionControl(
    postgresCreateArgs('Budgets DB'),
    postgresConnectionSummary(CONNECTION_ID, 'Budgets DB', 'cyan'),
  ),
  ...connectAndExpandControl(CONNECTION_ID),
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH, refresh: false, tabId: null },
    response: { meta: BIG_ROWS_META, source: 'server' },
  },
];
const PORT = [...bigRowsFixture(CONNECTION_ID).port, wideTableRead(CONNECTION_ID)];

async function centre(
  box: Promise<{ x: number; y: number; width: number; height: number } | null>,
) {
  const at = await box;
  if (!at) throw new Error('no box to click');
  return { x: at.x + at.width / 2, y: at.y + at.height / 2 };
}

test('interaction budgets: cell to editor, cached tab switch, cached tree expand', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Budgets DB');

  await (await findRow(page, BIG_ROWS_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await page.click(gridCellSelector(0, 'id'));
  const panel = page.locator('[data-testid="cell-editor-panel"]');
  await expect(panel).toBeVisible();

  const cells = [];
  for (let row = 0; row < 10; row++) {
    const cell = page.locator(gridCellSelector(row, 'hash'));
    cells.push({ text: await cell.innerText(), at: await centre(cell.boundingBox()) });
  }
  const cellTimes: number[] = [];
  for (let i = 0; i < SAMPLES; i++) {
    const { text, at } = cells[i % cells.length];
    cellTimes.push(await timed(() => page.mouse.click(at.x, at.y)));
    expect(await editorText(panel)).toBe(text);
  }
  expect(stats('cell-to-editor', cellTimes).p95).toBeLessThanOrEqual(50);

  await openRowMenu(page, WIDE_TABLE_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  const tabs = page.locator('[data-testid="tab"]');
  await expect(tabs).toHaveCount(2);
  const header = (column: string) =>
    page.locator(`[data-testid="grid-header-cell"][data-column="${column}"]`);
  await expect(header('int_a')).toBeVisible();
  const targets = [
    { column: 'hash', at: await centre(tabs.nth(0).boundingBox()) },
    { column: 'int_a', at: await centre(tabs.nth(1).boundingBox()) },
  ];
  const tabTimes: number[] = [];
  for (let i = 0; i < SAMPLES; i++) {
    const { column, at } = targets[i % 2];
    tabTimes.push(await timed(() => page.mouse.click(at.x, at.y)));
    expect(await header(column).count()).toBe(1);
  }
  expect(stats('cached-tab-switch', tabTimes).p95).toBeLessThanOrEqual(50);

  const schema = await findRow(page, APP_PATH);
  const twisty = await centre(schema.locator('[data-testid="tree-twisty"]').boundingBox());
  const child = page.locator(`[data-testid="tree-row"][data-path="${BIG_ROWS_PATH}"]`);
  const expandTimes: number[] = [];
  for (let i = 0; i < SAMPLES; i++) {
    await page.mouse.click(twisty.x, twisty.y);
    await expect(child).toHaveCount(0);
    expandTimes.push(await timed(() => page.mouse.click(twisty.x, twisty.y)));
    expect(await child.count()).toBe(1);
  }
  expect(stats('cached-tree-expand', expandTimes).p95).toBeLessThanOrEqual(50);
});
