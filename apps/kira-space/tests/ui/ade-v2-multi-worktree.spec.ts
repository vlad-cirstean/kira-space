import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { alertsApiBoard, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A task with several branches in one repository: each renders its own row. Contract
// ade-multi-worktree; backend half flows/adeflow TestMultiWorktree.

interface RowFx {
  id: string;
  name: string;
  setup: Record<string, unknown> | null;
}

test('two branches of one repository show as two rows and the repository stays pickable', async ({
  relaunch,
}) => {
  const [one, two] = contract<RowFx[]>('ade-multi-worktree', 'AdeTaskBoard.Board.branches');
  if (!one || !two) throw new Error('contract lacks two branches');
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: alertsApiBoard([
        { ...one, id: 'd_alerts_api', base: 'main' },
        { ...two, id: 'b_alerts_api2', base: 'main' },
      ]),
    },
  ]);
  await openTask(page, 'T_alerts');
  const row = (id: string) => page.locator(`${t('ade-task-branch')}[data-branch-id="${id}"]`);
  await expect(row('d_alerts_api')).toContainText(one.name);
  await expect(row('b_alerts_api2')).toContainText(two.name);
  await page.locator(t('ade-add-repo')).click();
  await expect(page.locator(t('ade-add-repo-option-repo-api'))).toBeVisible();
});
