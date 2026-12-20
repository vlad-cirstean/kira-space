import { expect, test } from './fixtures';
import { alertsApiBoard, openPlan, openTask } from './support/adeV2';
import { pick } from './support/branchMenu';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Contract ade-many-branches; backend half: flows/adeflow TestManyBranches.

const t = (id: string) => `[data-testid="${id}"]`;
const CARD = `${t('ade-card')}[data-task-id="T_alerts"]`;
const PANEL = t('ade-main-tab');

interface RowFx {
  id: string;
  name: string;
  setup: Record<string, unknown> | null;
}

// The task's api rows from one contract board; the unnamed row is the web repo's.
function boardFor(key: string) {
  const rows = contract<RowFx[]>('ade-many-branches', key).filter((r) => r.name !== '');
  const main = rows.map((r, i) => ({
    ...r,
    id: i === 0 ? 'd_alerts_api' : `b_alerts_api${i + 1}`,
    base: 'main',
  }));
  return [{ channel: IPC.adeTaskBoard, response: alertsApiBoard(main) }];
}

// The api branches of a list, in order; the web repo's draft row sorts by a repo label that loads
// late.
const names = async (list: import('@playwright/test').Locator): Promise<string[]> =>
  (await list.locator(t('ade-branch-name')).allTextContents())
    .map((n) => n.trim())
    .filter((n) => n !== 'New branch');

test('a task with many branches folds the temp ones, in tree order when opened', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, boardFor('AdeTaskService.Board#before'));
  const card = page.locator(CARD);
  const fold = card.locator(t('ade-branch-fold'));
  await expect(fold).toHaveText('5 more');
  expect(await names(card)).toEqual(['feat/main', 'feat/t3']);

  await fold.click();
  await expect(fold).toHaveText('Show less');
  expect(await names(card)).toEqual([
    'feat/main',
    'feat/t1',
    'feat/t2',
    'feat/t3',
    'feat/t4',
    'feat/t5',
    'feat/t6',
  ]);

  await openTask(page, 'T_alerts');
  const panelFold = page.locator(`${PANEL} ${t('ade-branch-fold')}`);
  await expect(panelFold).toHaveText('5 more');
  await expect(page.locator(`${PANEL} ${t('ade-task-branch')}`)).toHaveCount(3);
  await panelFold.click();
  await expect(page.locator(`${PANEL} ${t('ade-task-branch')}`)).toHaveCount(8);
  await panelFold.click();
  await expect(panelFold).toHaveText('5 more');
  await expect(fold).toHaveText('Show less');
});

test('a flipped branch shows beside the main one', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, boardFor('AdeTaskService.Board#flipped'));
  const card = page.locator(CARD);
  await expect(card.locator(t('ade-branch-fold'))).toHaveText('4 more');
  expect(await names(card)).toEqual(['feat/main', 'feat/t2', 'feat/t3']);
});

test('a branch whose folder the agent removed stays, still temp', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, boardFor('AdeTaskService.Board#folderGone'));
  const card = page.locator(CARD);
  await card.locator(t('ade-branch-fold')).click();
  expect(await names(card)).toContain('feat/t4');
});

test('the branch menu flags a branch temporary and back', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(
    relaunch,
    boardFor('AdeTaskService.Board#before'),
  );
  await openTask(page, 'T_alerts');
  await page.locator(`${PANEL} ${t('ade-branch-fold')}`).click();
  await pick(page, 'b_alerts_api3', 'ade-task-branch-temp');
  await expect.poll(() => calls(control, IPC.adeTaskSetBranchTemp)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSetBranchTemp)[0]?.args).toEqual({
    branchId: 'b_alerts_api3',
    temp: false,
  });
});

test('the toggle is a keyboard control that keeps focus', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, boardFor('AdeTaskService.Board#before'));
  const fold = page.locator(CARD).locator(t('ade-branch-fold'));
  await fold.focus();
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(fold).toHaveAttribute('aria-expanded', 'true');
  await expect(fold).toBeFocused();
  await page.keyboard.press('Space');
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await expect(fold).toBeFocused();
});
