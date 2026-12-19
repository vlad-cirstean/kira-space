import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import {
  type AdeBoardFx,
  adeBoard,
  adeBoardRow,
  adeFixture,
  contractBoardRow,
  openBranchTip,
  openPlan,
  openTask,
} from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Git moves the rows: a pushed branch, an inferred base and an unattached worktree with Attach.
// Contract ade-passive-git; backend half: flows/adeflow passivegit_test.go
// (TestPassiveGitBranchPushPR, TestPassiveGitWorktreePlacement, TestPassiveGitWorktreeGone).

const SCENARIO = 'ade-passive-git';
const TASK = 'T_cart';
const ROW = 'b_cart';
const TIP = 'c0ffee0000000000000000000000000000000000';
const t = (id: string) => `[data-testid="${id}"]`;
const row = (page: Page) => page.locator(`${t('ade-branch-row')}[data-branch-id="${ROW}"]`);

// The row as the backend reports it, unmerged so the tag rules reach the remote-commits one.
function remoteAheadFields(): Partial<AdeBoardFx['branches'][number]> {
  const [br] = contract<{ upstream: string; upstreamAhead: number; upstreamBehind: number }[]>(
    SCENARIO,
    'AdeTaskService.Board#remoteAhead',
  );
  if (!br) throw new Error('contract has no row');
  return {
    upstream: br.upstream,
    upstreamAhead: br.upstreamAhead,
    upstreamBehind: br.upstreamBehind,
    mergedIntoMain: false,
    mergedAt: null,
  };
}

function boardWith(
  key: 'pushed' | 'remoteAhead' | 'inferred' | 'goneKept',
  edit?: (b: AdeBoardFx) => void,
): AdeBoardFx {
  const extra =
    key === 'pushed' ? { remoteTip: TIP } : key === 'remoteAhead' ? remoteAheadFields() : {};
  return contractBoardRow(SCENARIO, key, ROW, TIP, extra, edit);
}

test('contract: a pushed branch shows Pushed on its row', async ({ relaunch }) => {
  const cr = contract<Record<string, unknown>>(SCENARIO, 'AdeTaskService.ChangeRequests#pushed');
  const fx = adeFixture<{ branches: Record<string, unknown> }>('change-requests');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('pushed') },
    {
      channel: IPC.adeTaskChangeRequests,
      response: { ...fx, branches: { ...fx.branches, [ROW]: cr } },
    },
  ]);
  await expect(row(page).locator(t('ade-branch-pushed'))).toHaveText('Pushed');
  await expect(row(page).locator(t('ade-branch-pr'))).toHaveAttribute('data-pr-state', 'open');
});

test('contract: a branch whose remote ref lags shows no Pushed', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: boardWith('pushed', (b) => {
        const br = b.branches.find((x) => x.id === ROW);
        if (br) br.remoteTip = 'older';
      }),
    },
  ]);
  await expect(row(page)).toBeVisible();
  await expect(row(page).locator(t('ade-branch-pushed'))).toHaveCount(0);
});

test('contract: new commits on the remote branch show a tag and a tooltip row', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('remoteAhead') },
    {
      channel: IPC.adeTaskChangeRequests,
      response: { ...adeFixture<object>('change-requests'), branches: {} },
    },
  ]);
  const tag = row(page).locator(t('ade-tag'));
  await expect(tag).toHaveAttribute('data-kind', 'remoteAhead');
  await expect(tag).toHaveAttribute('aria-label', '1 on origin/feat/x');
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip.locator(t('ade-branch-tip-remote'))).toHaveText('1 new commit on origin/feat/x');
});

test('contract: an inferred base is marked in the row tip', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('inferred') },
  ]);
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip).toContainText('feat/parent');
  await expect(tip.locator(t('ade-branch-tip-base-inferred'))).toHaveText('Base inferred');
});

test('contract: an unattached worktree waits on each candidate and Attach posts its args', async ({
  relaunch,
}) => {
  const [un] = contract<
    { branch: string; candidates: string[]; codeRepoId: string; path: string; seenAt: number }[]
  >(SCENARIO, 'AdeTaskService.Board#unattached');
  if (!un) throw new Error('contract has no unattached worktree');
  const withIt = adeBoard((b) => {
    b.unattached = [{ ...un, codeRepoId: 'repo-web-app', candidates: [TASK], seenAt: Date.now() }];
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: withIt },
  ]);
  await expect(
    page.locator(`[data-testid="ade-card"][data-task-id="${TASK}"] ${t('ade-task-status')}`),
  ).toHaveAttribute('data-kind', 'worktree unattached');
  await openTask(page, TASK);
  const bar = page.locator(t('ade-unattached-row'));
  await expect(bar).toContainText(un.branch);
  control.respond(
    IPC.adeTaskBoard,
    adeBoard(() => {}),
  );
  await bar.locator(t('ade-unattached-attach')).click();
  await expect.poll(() => calls(control, IPC.adeTaskAttachWorktree)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskAttachWorktree)[0]?.args).toEqual({
    taskId: TASK,
    codeRepoId: 'repo-web-app',
    path: un.path,
  });
  await expect(page.locator(t('ade-unattached-row'))).toHaveCount(0);
});

test('contract: a worktree added on a review task waits unattached with the task as candidate', async ({
  relaunch,
}) => {
  const [un] = contract<
    { branch: string; candidates: string[]; codeRepoId: string; path: string }[]
  >(SCENARIO, 'AdeTaskService.Board#reviewUnattached');
  if (!un) throw new Error('contract has no review-task unattached worktree');
  const withIt = adeBoard((b) => {
    b.unattached = [{ ...un, codeRepoId: 'repo-web-app', candidates: [TASK], seenAt: Date.now() }];
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: withIt },
  ]);
  await openTask(page, TASK);
  const bar = page.locator(t('ade-unattached-row'));
  await expect(bar).toContainText(un.branch);
});

test('contract: a merged row whose worktree went leaves a draft row for the repo', async ({
  relaunch,
}) => {
  const rows = contract<{ name: string; base: string }[]>(
    SCENARIO,
    'AdeTaskService.Board#goneMerged',
  );
  const [draft] = rows;
  if (!draft || rows.length !== 1 || draft.name !== '')
    throw new Error('contract has no draft row');
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoardRow(ROW, (cur) => ({
        ...cur,
        name: '',
        base: draft.base,
        baseBranchId: '',
        tip: '',
        remoteTip: '',
      })),
    },
  ]);
  await expect(row(page).locator(t('ade-branch-name'))).toHaveText('New branch');
  await expect(page.getByText('feat/m', { exact: true })).toHaveCount(0);
});

test('contract: an unmerged row whose worktree went stays, with no missing-branch line', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: boardWith('goneKept', (b) => {
        const br = b.branches.find((x) => x.id === ROW);
        if (br) br.worktree = '';
      }),
    },
  ]);
  await expect(row(page).locator(t('ade-branch-name'))).toHaveText('feat/u');
  await openTask(page, TASK);
  await expect(page.locator(t('ade-task-branch'))).toBeVisible();
  await expect(page.locator(t('ade-task-branch-missing'))).toHaveCount(0);
});
