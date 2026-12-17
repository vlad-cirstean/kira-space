import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, test } from './fixtures';
import { adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-git-exec; backend half: flows/adeflow gitexec_test.go (TestStateGitBookkeeping,
// TestGitBashChange), gitexecrebase_test.go (TestBashRebaseBase) and gitexecnew_test.go
// (TestExecForcePush), gitexecpush_test.go (TestExecPushNoCard).

const t = (id: string) => `[data-testid="${id}"]`;

const TASK = 'T_cart';
const ROW = 'b_cart';
const TREE = '~/kira-space-wts/web-app/cart-wt';

interface Fx extends Record<string, unknown> {
  name: string;
  branchMissing?: boolean;
  detached?: { head: string };
  base: string;
  basePendingFrom: string;
}

// The contract's masked ids become the fixture board's.
function boardWith(key: 'followed' | 'detached' | 'missing' | 'rebased' | 'rebased-main') {
  const [fx] = contract<Fx[]>('ade-git-exec', `AdeTaskService.Board#${key}`);
  if (!fx) throw new Error('contract has no row');
  return adeBoard((b) => {
    const at = b.branches.findIndex((x) => x.id === ROW);
    const cur = b.branches[at];
    if (!cur) throw new Error(`${ROW} missing`);
    b.branches[at] = {
      ...cur,
      name: fx.name,
      base: fx.base,
      baseBranchId: '',
      basePendingFrom: fx.basePendingFrom,
      worktree: fx.detached || fx.branchMissing ? '' : TREE,
      branchMissing: fx.branchMissing,
      detached: fx.detached
        ? {
            head: fx.detached.head,
            worktree: TREE,
            holder: { kind: 'none', taskId: '', branchId: '', worktree: '' },
          }
        : undefined,
    };
  });
}

const rowOf = (page: Page, testid: string) => page.locator(`${t(testid)}[data-branch-id="${ROW}"]`);

async function openPanel(page: Page): Promise<void> {
  await openTask(page, TASK);
  await rowOf(page, 'ade-task-branch').click();
}

test('contract: after state branch.switch the row shows the new name and the panel reads checked out', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('followed') },
  ]);
  await expect(rowOf(page, 'ade-branch-row').locator(t('ade-branch-name'))).toHaveText(
    'feat/login-2',
  );
  await expect(page.locator(t('ade-branch-checked-out'))).toHaveCount(0);
  await openPanel(page);
  const line = page.locator(t('ade-panel-checkout'));
  await expect(line).not.toHaveAttribute('data-mismatch', 'true');
  await expect(line).toHaveText('Checked out: feat/login-2');
});

test('contract: a folder left on a detached commit shows it everywhere', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('detached') },
  ]);
  await expect(rowOf(page, 'ade-branch-row').locator(t('ade-branch-checked-out'))).toBeVisible();
  await openPanel(page);
  const line = page.locator(t('ade-panel-checkout'));
  await expect(line).toHaveAttribute('data-mismatch', 'true');
  await expect(line).toHaveText('Worktree is on a detached commit');
});

test('contract: a branch removed outside Kira Space is flagged missing', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('missing') },
  ]);
  await openPanel(page);
  const line = page.locator(t('ade-panel-checkout'));
  await expect(line).toHaveAttribute('data-mismatch', 'true');
  await expect(line).toContainText('Branch missing');
  await expect(line).toContainText('feat/ext');
});

test('contract: an exec push raises no approval card', async ({ relaunch }) => {
  const items = contract<ApprovalItem[]>('ade-git-exec', 'ApprovalsService.List#execPush');
  expect(items).toEqual([]);
  const { window: page } = await relaunch({});
  await pushApprovals(
    page,
    items.map((i) => liveItem(i)),
  );
  await expect(page.locator(t('approval-operation'))).toHaveCount(0);
});

test('contract: a force-with-lease push card is destructive', async ({ relaunch }) => {
  const it = contract<ApprovalItem>('ade-git-exec', 'ApprovalsService.List#forcePush');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  // The action, remote and branch lead; the lease flag follows with its note.
  const headline = page.locator(t('exec-approval-headline'));
  await expect(headline).toContainText('push');
  await expect(page.locator(t('exec-approval-field-action'))).toContainText('push');
  await expect(page.locator(t('exec-approval-field-remote'))).toContainText('origin');
  await expect(page.locator(t('exec-approval-field-branch'))).toContainText('feat/lease');
  await expect(page.locator(t('exec-approval-field-forceWithLease'))).toContainText(
    'Force with lease',
  );
  await expect(page.locator(t('exec-approval-field-note'))).toContainText(
    'Overwrites remote history',
  );
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('git -C');
  await page.locator(t('exec-approval-raw-toggle')).click();
  await expect(page.locator(t('exec-approval-raw-line')).first()).toContainText('git -C');
  await expect(page.locator(t('exec-approval-raw-line')).nth(1)).toContainText(
    '--force-with-lease',
  );
  await expect(page.locator(t('approval-target-name'))).toContainText('api');
});

test('contract: after a Bash rebase and state branch.base onto develop the row shows the new base', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased') },
  ]);
  const marker = rowOf(page, 'ade-branch-row').locator(t('ade-base-marker'));
  await expect(marker).toContainText('develop');
  await expect(marker).not.toHaveAttribute('data-pending', /.+/);
});

test('contract: a base set back to main drops the base marker', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased-main') },
  ]);
  await expect(rowOf(page, 'ade-branch-row').locator(t('ade-base-marker'))).toHaveCount(0);
});
