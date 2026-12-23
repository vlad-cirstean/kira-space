import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { alertsApiBoard, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A task row shows its own worktree create, remove and failure. Contract ade-worktree-ops; backend
// half flows/adeflow TestArchiveOneRepoFails.

interface RowFx {
  name: string;
  setup: Record<string, unknown> | null;
  worktreeError?: string;
}

test('rows show creating, removing and the failure of their own worktree', async ({ relaunch }) => {
  const rows = contract<RowFx[]>('ade-worktree-ops', 'AdeTaskBoard.Board.branches');
  const failed = rows.find((r) => r.worktreeError);
  const [creating, removing] = rows.filter((r) => !r.worktreeError);
  if (!failed || !creating || !removing) throw new Error('contract lacks the three rows');
  const ids = { failed: 'd_alerts_api', creating: 'b_alerts_c', removing: 'b_alerts_r' };
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: alertsApiBoard([
        { ...failed, id: ids.failed },
        { ...creating, id: ids.creating, worktreeOp: 'creating', base: 'main' },
        { ...removing, id: ids.removing, worktreeOp: 'removing', base: 'main' },
      ]),
    },
  ]);
  await openTask(page, 'T_alerts');
  const tag = (id: string) =>
    page.locator(`${t('ade-task-branch')}[data-branch-id="${id}"] ${t('ade-tag')}`);
  await expect(tag(ids.creating)).toHaveAttribute('aria-label', 'Creating worktree');
  await expect(tag(ids.removing)).toHaveAttribute('aria-label', 'Removing worktree');
  await expect(tag(ids.failed)).toHaveAttribute('aria-label', 'Worktree failed');
  await tag(ids.failed).hover();
  await expect(page.getByRole('tooltip')).toContainText(failed.worktreeError ?? '');
});
