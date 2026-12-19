import type { Page } from '@playwright/test';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneAttachWorktree: a worktree found beside a running session
// waits as unattached, Attach needs the write flag, and a pushed branch reads Pushed.

const t = (id: string) => `[data-testid="${id}"]`;
type Board = {
  tasks: { id: string; title: string; branchIds: string[] }[];
  branches: {
    id: string;
    taskId: string;
    tip: string;
    remoteTip?: string;
    base: string;
    baseInferred?: boolean;
  }[];
  unattached: { codeRepoId: string; path: string }[];
};
const board = () =>
  structuredClone(contract<Board>('mobile-attach-worktree', 'http:GET /api/ade/board#unattached'));
const taskId = (b: Board) => b.tasks.find((x) => x.title === 'Fix login')?.id ?? '';

async function openTask(page: Page, url: string, b: Board): Promise<void> {
  await page.goto(`${url}task/${encodeURIComponent(taskId(b))}`);
  await expect(page.locator(t('task-title'))).toHaveText('Fix login');
}

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
});

test('contract: Attach posts the args the flow test sends, once, with a key', async ({
  page,
  server,
  app,
}) => {
  const b = board();
  server.state.replies.board = b;
  const want = contract<{ taskId: string; codeRepoId: string; path: string }>(
    'mobile-attach-worktree',
    'args:POST /api/ade/worktrees/attach',
  );
  await app();
  await openTask(page, server.url, b);
  const need = page.locator(`${t('task-needs')}[data-kind="worktree unattached"]`);
  await expect(need).toContainText('feat/found');
  await need.locator(t('needs-worktree-attach')).click();
  await expect.poll(() => posts(server, '/api/ade/worktrees/attach').length).toBe(1);
  const [call] = posts(server, '/api/ade/worktrees/attach');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({ ...want, taskId: taskId(b) });
  expect(call?.key).not.toBe('');
});

test('without the write permission there is no Attach', async ({ page, server, app }) => {
  const b = board();
  server.state.replies.board = b;
  server.state.permissions = { write: false, agentInput: false };
  await app();
  await openTask(page, server.url, b);
  await expect(page.locator(`${t('task-needs')}[data-kind="worktree unattached"]`)).toBeVisible();
  await expect(page.locator(t('needs-worktree-attach'))).toHaveCount(0);
});

test('a branch whose remote tip is its tip reads Pushed, an inferred base is marked', async ({
  page,
  server,
  app,
}) => {
  const b = board();
  for (const br of b.branches) {
    br.remoteTip = br.tip;
    br.base = 'feat/parent';
    br.baseInferred = true;
  }
  // The contract masks the task's branch ids.
  for (const task of b.tasks)
    task.branchIds = b.branches.filter((x) => x.taskId === task.id).map((x) => x.id);
  server.state.replies.board = b;
  await app();
  await openTask(page, server.url, b);
  await expect(page.locator(t('phone-branch-pushed')).first()).toHaveText('Pushed');
  await expect(page.locator(t('phone-branch-inferred')).first()).toHaveText(
    'Base feat/parent, inferred',
  );
});

// Backend half: adeflow TestPassiveGitRemoteCommits, contract ade-passive-git.
test('contract: new commits on the remote branch show a fact and the tag', async ({
  page,
  server,
  app,
}) => {
  const [fx] = contract<{ upstream: string; upstreamAhead: number; upstreamBehind: number }[]>(
    'ade-passive-git',
    'AdeTaskService.Board#remoteAhead',
  );
  if (!fx) throw new Error('contract has no row');
  const b = board();
  for (const br of b.branches)
    Object.assign(br, {
      upstream: fx.upstream,
      upstreamAhead: fx.upstreamAhead,
      upstreamBehind: fx.upstreamBehind,
    });
  for (const task of b.tasks)
    task.branchIds = b.branches.filter((x) => x.taskId === task.id).map((x) => x.id);
  server.state.replies.board = b;
  await app();
  await openTask(page, server.url, b);
  await expect(page.locator(t('phone-branch-remote')).first()).toHaveText(
    '1 new commit on origin/feat/x',
  );
  await expect(page.locator(t('phone-branch-tag')).first()).toHaveText('1 on origin/feat/x');
});

// Backend half: adeflow TestPassiveGitWorktreeGone, contract ade-passive-git. The fixture board's
// task's first branch takes the contract row; a merged row is gone and leaves the repo's draft row.
type GoneRow = { name: string; base: string };

test('contract: a gone row with unmerged work stays, a merged one leaves a draft row', async ({
  page,
  server,
  app,
}) => {
  const [kept] = contract<GoneRow[]>('ade-passive-git', 'AdeTaskService.Board#goneKept');
  const [draft] = contract<GoneRow[]>('ade-passive-git', 'AdeTaskService.Board#goneMerged');
  if (!kept || !draft || draft.name !== '') throw new Error('contract has no gone rows');
  const b = board();
  const first = b.branches.find((x) => x.taskId === taskId(b));
  if (!first) throw new Error('board has no branch');
  for (const task of b.tasks)
    task.branchIds = b.branches.filter((x) => x.taskId === task.id).map((x) => x.id);
  const rowOf = () => page.locator(`${t('phone-branch')}[data-branch-id="${first.id}"]`);
  Object.assign(first, { name: kept.name, base: kept.base, worktree: '' });
  server.state.replies.board = b;
  await app();
  await openTask(page, server.url, b);
  await expect(rowOf()).toContainText(kept.name);
  Object.assign(first, { name: draft.name, base: draft.base });
  await page.reload();
  await expect(page.getByText(kept.name, { exact: true })).toHaveCount(0);
});
