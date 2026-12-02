import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, test } from './fixtures';
import { adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Git through exec: the task row follows what git did in its folder, and an exec git call that needs
// the owner parks as an exec.run item. Contract ade-git-exec; backend half: flows/adeflow gitexec_test.go
// (TestGitExec, TestGitExecExternalChange).

const t = (id: string) => `[data-testid="${id}"]`;

const TASK = 'T_cart';
const ROW = 'b_cart';
const TREE = '~/kira-space-wts/web-app/cart-wt';

interface Fx extends Record<string, unknown> {
  name: string;
  branchMissing?: boolean;
  detached?: { head: string };
}

// The contract's masked ids become the fixture board's.
function boardWith(key: 'followed' | 'detached' | 'missing') {
  const [fx] = contract<Fx[]>('ade-git-exec', `AdeTaskService.Board#${key}`);
  if (!fx) throw new Error('contract has no row');
  return adeBoard((b) => {
    const at = b.branches.findIndex((x) => x.id === ROW);
    const cur = b.branches[at];
    if (!cur) throw new Error(`${ROW} missing`);
    b.branches[at] = {
      ...cur,
      name: fx.name,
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
  await expect(page.locator(t('exec-approval-summary'))).toContainText('Remove worktree');
  await expect(page.locator(t('exec-approval-argv'))).toContainText('git -C');
  await expect(page.locator(t('exec-approval-argv'))).toContainText('worktree remove');
  await expect(page.locator(t('approval-target-name'))).toContainText('api');
});

// One branch on two tasks: each row shows the shared glyph naming the other task.
const OTHER_TASK = 'T_search';
const OTHER_ROW = 'b_search';

function sharedBoard() {
  const pair = contract<Fx[]>('ade-git-exec', 'AdeTaskService.Board#shared');
  const [fx] = pair;
  if (!fx || pair.length !== 2) throw new Error('contract has no shared pair');
  return adeBoard((b) => {
    const patch = (id: string, peer: { taskId: string; branchId: string }) => {
      const at = b.branches.findIndex((x) => x.id === id);
      const cur = b.branches[at];
      if (!cur) throw new Error(`${id} missing`);
      b.branches[at] = { ...cur, name: fx.name, shared: [{ ...peer, attached: false }] };
    };
    patch(ROW, { taskId: OTHER_TASK, branchId: OTHER_ROW });
    patch(OTHER_ROW, { taskId: TASK, branchId: ROW });
  });
}

test('contract: a branch on two tasks shows the shared glyph with the other task', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: sharedBoard() },
  ]);
  const row = page.locator(`${t('ade-branch-row')}[data-branch-id="${ROW}"]`);
  await expect(row.locator(t('ade-branch-name'))).toHaveText('feat/shared');
  const glyph = row.locator(t('ade-branch-shared'));
  await expect(glyph).toBeVisible();
  await expect(glyph).toHaveAttribute('aria-label', /Search v2/);
  await expect(row.locator(t('ade-branch-detached'))).toHaveCount(0);
});

test('the task panel Main tab shows the same shared glyph', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: sharedBoard() },
  ]);
  await openTask(page, TASK);
  await expect(
    page
      .locator(`${t('ade-task-branch')}[data-branch-id="${ROW}"]`)
      .locator(t('ade-branch-shared')),
  ).toBeVisible();
  await openTask(page, OTHER_TASK);
  await expect(
    page
      .locator(`${t('ade-task-branch')}[data-branch-id="${OTHER_ROW}"]`)
      .locator(t('ade-branch-shared')),
  ).toBeVisible();
});
