import { expect, test } from './fixtures';
import { adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A task row shows its own worktree create, remove and failure. Contract ade-worktree-ops; backend
// half flows/adeflow TestArchiveOneRepoFails.

const t = (id: string) => `[data-testid="${id}"]`;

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
      response: adeBoard((b) => {
        const task = b.tasks.find((x) => x.id === 'T_alerts');
        const api = b.branches.find((x) => x.id === ids.failed);
        if (!task || !api) throw new Error('T_alerts rows missing');
        Object.assign(api, {
          ...failed,
          id: ids.failed,
          taskId: 'T_alerts',
          codeRepoId: 'repo-api',
        });
        const extra = [
          { ...creating, id: ids.creating, worktreeOp: 'creating' },
          { ...removing, id: ids.removing, worktreeOp: 'removing' },
        ];
        for (const row of extra) {
          (task.branchIds as string[]).push(row.id);
          b.branches.push({ ...row, taskId: 'T_alerts', codeRepoId: 'repo-api', base: 'main' });
        }
      }),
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
