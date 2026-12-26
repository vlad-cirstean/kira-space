// The git and ADE write dialogs, for the look compare only. No committed picture.
import { expect, look, test } from '../ui/fixtures';
import { adeFixture, openPlan, revealRow } from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import {
  openPortGraph,
  PICKER_RESULTS,
  rootRow,
  SHA_A,
  singleRowChunks,
} from '../ui/support/gitUiPortFixtures';
import { IPC } from '../ui/support/ipcChannels';

test('git worktrees popover with a refused removal', async ({ relaunch }) => {
  const list = PICKER_RESULTS['worktree.list'].worktrees;
  const path = '/tmp/port-repo-wt';
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: {
      ...PICKER_RESULTS,
      'worktree.list': {
        worktrees: [
          ...list,
          { ...list[0], path, branch: 'refs/heads/wt', isMain: false, isCurrent: false },
        ],
      },
      'preflight.worktreeRemove': {
        ...(contract('git-worktree-remove', 'git:preflight.worktreeRemove#dirty') as object),
        path,
      },
    },
  });
  await page.locator('[data-testid="branch-trigger"]').click();
  await page.getByRole('button', { name: /^Worktrees/ }).click();
  await page.getByRole('button', { name: 'Remove worktree' }).click();
  await expect(page.locator('[data-testid="git-worktree-refusal"]')).toBeVisible();
  await look(page, 'git-worktree-refusal.png', { picture: false });
});

test('git create worktree dialog', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: {
      ...PICKER_RESULTS,
      'preflight.worktreeAdd': {
        path: '/tmp/port-repo-worktree',
        mode: 'detach',
        branch: undefined,
        blockers: [],
        notes: [],
        verdict: 'clean',
        routes: [],
      },
    },
  });
  await page.locator('[data-testid="message-subject"]').first().click({ button: 'right' });
  await page.click('[data-testid="menu-item-createWorktreeHere"]');
  await expect(page.locator('[data-testid="worktree-mode-detach"]')).toBeVisible();
  await look(page, 'git-worktree-create.png', { picture: false });
});

test('ade force push dialog', async ({ relaunch }) => {
  const board = adeFixture<{ plan: object }>('board');
  const response = { ...board, plan: { ...board.plan, unpushed: { b_deps: true } } };
  const { window: page } = await openPlan(relaunch, [{ channel: IPC.adeTaskBoard, response }]);
  await revealRow(page, 'b_deps', 'board', 'ade-force-push');
  await page.click('[data-testid="ade-force-push"]');
  await look(page.locator('[data-testid="ade-confirm-dialog"]'), 'ade-force-push.png', {
    picture: false,
  });
});
