import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { alertsApiContract, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';

// Contract ade-agent-multi-worktree; backend half: flows/adeflow TestAgentMultiWorktree.

const boardOf = (key: string) => alertsApiContract('ade-agent-multi-worktree', key);

test('two agent branches of one repository render as two rows', async ({ relaunch }) => {
  const { rows, control } = boardOf('AdeTaskService.Board#before');
  expect(rows.map((r) => r.name)).toEqual(['feat/one', 'feat/two']);
  const { window: page } = await openPlan(relaunch, control);
  await openTask(page, 'T_alerts');
  // feat/two is temp: the Main tab folds it until opened.
  await page.locator(`${t('ade-main-tab')} ${t('ade-branch-fold')}`).click();
  const row = (id: string) => page.locator(`${t('ade-task-branch')}[data-branch-id="${id}"]`);
  await expect(row('d_alerts_api')).toContainText('feat/one');
  await expect(row('b_alerts_api2')).toContainText('feat/two');
});

test('after the agent removes one worktree only the other branch stays', async ({ relaunch }) => {
  const { rows, control } = boardOf('AdeTaskService.Board#afterRemove');
  expect(rows.map((r) => r.name)).toEqual(['feat/one']);
  const { window: page } = await openPlan(relaunch, control);
  await openTask(page, 'T_alerts');
  const branches = page.locator(t('ade-task-branch'));
  await expect(
    page.locator(`${t('ade-task-branch')}[data-branch-id="d_alerts_api"]`),
  ).toContainText('feat/one');
  await expect(branches.filter({ hasText: 'feat/two' })).toHaveCount(0);
  await expect(branches.filter({ hasText: 'feat/one' })).toHaveCount(1);
});
