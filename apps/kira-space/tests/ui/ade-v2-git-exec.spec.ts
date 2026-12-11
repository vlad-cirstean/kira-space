import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, test } from './fixtures';
import { adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-git-exec; backend half: flows/adeflow gitexec_test.go (TestGitExec,
// TestGitExecExternalChange) and gitexecrebase_test.go (TestGitExecRebase).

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

test('contract: after switch -c the row shows the new name and the panel reads checked out', async ({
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
  await expect(line).toContainText('feat/ext-2');
});

test('contract: a git worktree remove card is destructive and names the repository', async ({
  relaunch,
}) => {
  const it = contract<ApprovalItem>('ade-git-exec', 'ApprovalsService.List#worktreeRemove');
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Destructive');
  // The action, worktree path and force pill are fields; the folder shows only in the header.
  const headline = page.locator(t('exec-approval-headline'));
  await expect(headline).toContainText('worktree remove');
  await expect(page.locator(t('exec-approval-field-action'))).toContainText('worktree remove');
  await expect(
    headline.locator(t('exec-approval-field-path')).locator('[data-token="path"]'),
  ).toBeVisible();
  await expect(page.locator(t('exec-approval-field-directory'))).toHaveCount(0);
  await expect(page.locator(t('exec-approval-field-force'))).toBeVisible();
  await expect(page.locator(t('exec-approval-fields'))).not.toContainText('git -C');
  await page.locator(t('exec-approval-raw-toggle')).click();
  await expect(page.locator(t('exec-approval-raw-line')).first()).toContainText('git -C');
  await expect(page.locator(t('exec-approval-raw-line')).first()).toContainText('worktree remove');
  await expect(page.locator(t('approval-target-name'))).toContainText('api');
});

test('contract: after an agent rebase onto develop the row shows the new base', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased') },
  ]);
  const marker = rowOf(page, 'ade-branch-row').locator(t('ade-base-marker'));
  await expect(marker).toContainText('develop');
  await expect(marker).not.toHaveAttribute('data-pending', /.+/);
});

test('contract: a rebase back onto main drops the base marker', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased-main') },
  ]);
  await expect(rowOf(page, 'ade-branch-row').locator(t('ade-base-marker'))).toHaveCount(0);
});
