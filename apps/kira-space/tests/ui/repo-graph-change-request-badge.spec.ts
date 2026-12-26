import { expect, part, test } from './fixtures';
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
  hidden: false,
};

const CONTROL: ControlSnapshot[] = [{ channel: IPC.codeWorkspaceListRepos, response: [REPO] }];

// Collapsed order: F0 [placeholder] G0 G1 M0 M1 M2. feature-older: G0 tip (row 2), G1 oldest.
const URL = 'https://github.com/acme/widgets/pull/42';
const TIP_ROW = 2;
const NON_TIP_ROW = 3;

function message(page: import('@workbench/testing/ui/driver/api').UiPage, row: number) {
  return page.locator(
    `[data-testid="commit-grid"] ${part('grid-row')}[data-row="${row}"] ${part('grid-cell-message')}`,
  );
}

async function openRepo(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  title: string,
  more: Record<string, unknown> = {},
) {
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
            title,
            url: URL,
            state: 'open',
            headRef: 'feature-older',
            headSha: MULTI_BRANCH_SHAS.featureOlderTip,
            baseRef: 'main',
            updatedAt: 0,
          },
        ],
      },
      ...more,
    },
    [buildGraphStreamChunk(REPO.repoId, 0, buildMultiBranchChunk())],
  );
  await page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`).click();
}

test('a PR badges only the commit its head points at, not the rest of its branch', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await openRepo(page, 'feature-older');
  await expect(message(page, NON_TIP_ROW)).toBeVisible();

  await message(page, NON_TIP_ROW).click();

  await expect(message(page, TIP_ROW).locator('[data-testid="badge-change-request"]')).toHaveText(
    '#42',
  );
  await expect(
    message(page, NON_TIP_ROW).locator('[data-testid="badge-change-request"]'),
  ).toHaveCount(0);
});

test('the request badge says its text on hover and opens the request', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [...CONTROL, { channel: IPC.gitHostOpenChangeRequestUrl, response: null }],
  });
  await openRepo(page, 'Older work', { 'changeRequest.browserUrl': { url: URL } });
  const badge = message(page, TIP_ROW).locator('[data-testid="badge-change-request"]');
  // A selection is what resolves the badge; the second click closes the pane again.
  await message(page, NON_TIP_ROW).click();
  await expect(badge).toHaveText('#42');
  await message(page, NON_TIP_ROW).click();
  await expect(page.locator('[data-testid="detail-region"]')).toHaveCount(0);

  const tooltip = page.locator('[data-slot="tooltip-content"]');
  await badge.hover();
  await expect(tooltip).toContainText('Older work');

  await badge.click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.gitHostOpenChangeRequestUrl))
    .toHaveLength(1);
  await expect(page.locator('[data-testid="detail-region"]')).toHaveCount(0);
});
