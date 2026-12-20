import { expect, test } from './fixtures';
import { alertsApiBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-agent-multi-worktree; backend half: flows/adeflow TestAgentMultiWorktree.

const t = (id: string) => `[data-testid="${id}"]`;

interface RowFx {
  id: string;
  name: string;
  setup: Record<string, unknown> | null;
}

// The task's api rows from one contract board; the unnamed row is the web repo's.
function apiRows(key: string): RowFx[] {
  return contract<RowFx[]>('ade-agent-multi-worktree', key).filter((r) => r.name !== '');
}

function planFor(rows: RowFx[]) {
  const main = rows.map((r, i) => ({
    ...r,
    id: i === 0 ? 'd_alerts_api' : `b_alerts_api${i + 1}`,
    base: 'main',
  }));
  return [{ channel: IPC.adeTaskBoard, response: alertsApiBoard(main) }];
}

test('two agent branches of one repository render as two rows', async ({ relaunch }) => {
  const rows = apiRows('AdeTaskService.Board#before');
  expect(rows.map((r) => r.name)).toEqual(['feat/one', 'feat/two']);
  const { window: page } = await openPlan(relaunch, planFor(rows));
  await openTask(page, 'T_alerts');
  // feat/two is temp: the Main tab folds it until opened.
  await page.locator(`${t('ade-main-tab')} ${t('ade-branch-fold')}`).click();
  const row = (id: string) => page.locator(`${t('ade-task-branch')}[data-branch-id="${id}"]`);
  await expect(row('d_alerts_api')).toContainText('feat/one');
  await expect(row('b_alerts_api2')).toContainText('feat/two');
});

test('after the agent removes one worktree only the other branch stays', async ({ relaunch }) => {
  const rows = apiRows('AdeTaskService.Board#afterRemove');
  expect(rows.map((r) => r.name)).toEqual(['feat/one']);
  const { window: page } = await openPlan(relaunch, planFor(rows));
  await openTask(page, 'T_alerts');
  const branches = page.locator(t('ade-task-branch'));
  await expect(
    page.locator(`${t('ade-task-branch')}[data-branch-id="d_alerts_api"]`),
  ).toContainText('feat/one');
  await expect(branches.filter({ hasText: 'feat/two' })).toHaveCount(0);
  await expect(branches.filter({ hasText: 'feat/one' })).toHaveCount(1);
});
