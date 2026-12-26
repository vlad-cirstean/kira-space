// Git's empty and blocked panels, fed by the UI specs' contracts. No committed picture.
import { expect, look, test } from '../ui/fixtures';
import { adeV2Control } from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { installGitStreamMock } from '../ui/support/gitStreamMock';
import { IPC } from '../ui/support/ipcChannels';

const REPO = {
  id: 'repo-panels-1',
  name: 'panels-repo',
  root: '/tmp/panels-repo',
  repoId: '/tmp/panels-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

const repoOpen = (head: object) => ({
  kind: 'ok',
  repo: {
    repoId: REPO.repoId,
    root: REPO.root,
    gitDir: `${REPO.root}/.git`,
    commonDir: `${REPO.root}/.git`,
    isBare: false,
    isLinkedWorktree: false,
    head,
  },
});

const NO_REPOS = adeV2Control([
  { channel: IPC.windowsEnsure, response: { mode: 'git' } },
  { channel: IPC.codeWorkspaceListRepos, response: [] },
]);
const CONTROL = [{ channel: IPC.codeWorkspaceListRepos, response: [REPO] }];
const row = `[data-testid="repo-row"][data-repo-id="${REPO.id}"]`;

test('git start: no repositories', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: NO_REPOS });
  await expect(page.locator('[data-testid="git-start"]')).toBeVisible();
  await look(page, 'git-start.png', { picture: false });
});

test('git: repository with no commit', async ({ relaunch }) => {
  const head = { kind: 'unborn', name: 'main' };
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(
    page,
    REPO.repoId,
    {
      'repo.open': repoOpen(head),
      'refs.list': { branches: [], remoteBranches: [], tags: [], head },
    },
    [],
  );
  await page.locator(row).click();
  await expect(page.locator('[data-testid="empty-repository-panel"]')).toBeVisible();
  await look(page, 'git-empty.png', { picture: false });
});

test('git: unusable git', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(
    page,
    REPO.repoId,
    { 'app.init': contract('git-path', 'git:app.init#unusable') },
    [],
  );
  await page.locator(row).click();
  await expect(page.locator('[data-testid="git-blocked-panel"]')).toBeVisible();
  await look(page, 'git-blocked.png', { picture: false });
});
