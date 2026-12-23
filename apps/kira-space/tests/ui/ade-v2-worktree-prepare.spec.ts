import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem } from '@workbench/testing/ui/approvals';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { FIXED_NOW, openPlan } from './support/adeV2';
import { seedApprovals } from './support/approvals';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Contract ade-worktree-prepare; backend half: flows/adeflow TestWorktreePrepare
// (worktreeprepare_test.go).

function prepareItem(): ApprovalItem {
  const [it] = contract<ApprovalItem[]>(
    'ade-worktree-prepare',
    'ApprovalsService.List#worktreePrepare',
  );
  if (!it) throw new Error('contract has no item');
  return liveItem(it, 1800, FIXED_NOW);
}

test('worktree.prepare approval shows the repo, branch, script and whose work it is', async ({
  relaunch,
}) => {
  const it = prepareItem();
  const { window: page, control } = await openPlan(relaunch, [
    ...seedApprovals([it]),
    { channel: IPC.approvalsAnswer, response: answeredOk([it.id]) },
  ]);
  const dialog = page.locator(t('approvals-dialog'));
  await expect(dialog).toBeVisible();
  await expect(dialog.locator(t('approval-operation'))).toHaveText('Run prepare script');
  const body = dialog.locator(t(`approval-item-${it.id}`));
  await expect(body.locator(t('ade-worktree-prepare-note'))).toContainText(
    'Review of Test Author’s work',
  );
  const repo = body.locator(t('ade-worktree-prepare-repo'));
  await expect(repo).toHaveCount(1);
  await expect(repo).toContainText('lib');
  await expect(repo).toContainText('sara/topic');
  await expect(repo.locator(t('ade-worktree-prepare-script'))).toHaveText(
    'echo ran >> prepared.marker',
  );
  await dialog.locator(t(`approval-approve-${it.id}`)).click();
  await expect.poll(() => calls(control, IPC.approvalsAnswer)).toHaveLength(1);
  expect(calls(control, IPC.approvalsAnswer)[0]?.args).toMatchObject({
    ids: [it.id],
    approve: true,
  });
});

test('worktree.prepare deny sends approve false', async ({ relaunch }) => {
  const it = prepareItem();
  const { window: page, control } = await openPlan(relaunch, [
    ...seedApprovals([it]),
    { channel: IPC.approvalsAnswer, response: answeredOk([it.id]) },
  ]);
  const dialog = page.locator(t('approvals-dialog'));
  await dialog.locator(t(`approval-deny-${it.id}`)).click();
  await expect.poll(() => calls(control, IPC.approvalsAnswer)).toHaveLength(1);
  expect(calls(control, IPC.approvalsAnswer)[0]?.args).toMatchObject({
    ids: [it.id],
    approve: false,
  });
});
