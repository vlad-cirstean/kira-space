import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import { installGitStreamMock } from './support/gitStreamMock';
import {
  buildGraphStreamChunk,
  buildMultiBranchChunk,
  buildMultiBranchRefsList,
  MULTI_BRANCH_SHAS,
} from './support/graphStreamFixture';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

const REPO = {
  id: 'repo-pr-1',
  name: 'pr-repo',
  root: '/tmp/pr-repo',
  repoId: '/tmp/pr-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
};

const CONTROL: ControlSnapshot[] = [{ channel: IPC.codeWorkspaceListRepos, response: [REPO] }];

// Collapsed order: F0 [placeholder] G0 G1 M0 M1 M2. feature-older: G0 tip (row 2), G1 oldest.
const TIP_ROW = 2;
const NON_TIP_ROW = 3;

function message(page: import('@workbench/testing/ui/driver/api').UiPage, row: number) {
  return page.locator(
    `[data-testid="commit-grid"] ${part('grid-row')}[data-row="${row}"] ${part('grid-cell-message')}`,
  );
}

test('a PR badges only the commit its head points at, not the rest of its branch', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(
    page,
    REPO.repoId,
    {
      'repo.open': {
        kind: 'ok',
        repo: {
          repoId: REPO.repoId,
          root: REPO.root,
          gitDir: `${REPO.root}/.git`,
          commonDir: `${REPO.root}/.git`,
          isBare: false,
          isLinkedWorktree: false,
          head: { kind: 'branch', name: 'main' },
        },
      },
      'refs.list': buildMultiBranchRefsList(),
      'commit.resolveChangeRequests': {
        kind: 'ok',
        changeRequests: [
          {
            number: 42,
            title: 'feature-older',
            url: 'https://github.com/acme/widgets/pull/42',
            state: 'open',
            headRef: 'feature-older',
            headSha: MULTI_BRANCH_SHAS.featureOlderTip,
            baseRef: 'main',
            updatedAt: 0,
          },
        ],
      },
    },
    [buildGraphStreamChunk(REPO.repoId, 0, buildMultiBranchChunk())],
  );
  await page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`).click();
  await expect(message(page, NON_TIP_ROW)).toBeVisible();

  await message(page, NON_TIP_ROW).click();

  await expect(message(page, TIP_ROW).locator('[data-testid="badge-change-request"]')).toHaveText(
    '#42',
  );
  await expect(
    message(page, NON_TIP_ROW).locator('[data-testid="badge-change-request"]'),
  ).toHaveCount(0);
});
