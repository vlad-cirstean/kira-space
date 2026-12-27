import { expect, part, test } from './fixtures';
import { contract } from './support/contract';
import { gitStreamParams } from './support/gitStreamMock';
import {
  openPortGraph,
  openRefsPopover,
  PICKER_RESULTS,
  PORT_REPO,
  refRow,
  rootRow,
  SHA_A,
  SHA_B,
  singleRowChunks,
} from './support/gitUiPortFixtures';

// The branch picker's four-tab fold inside Space. Ported from the VS Code webview suite.

test('four tabs show badges that match the seeded counts', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch);
  await expect(
    page.locator('[data-testid="branch-tabs"] [data-testid="picker-tab-badge"]'),
  ).toHaveText(['2', '1', '1', '1']);
});

test('Stashes swaps the body and relabels the filter', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch);
  await page.getByRole('button', { name: /^Stashes/ }).click();
  await expect(page.locator('[data-testid="branch-section"][aria-label="Stashes"]')).toBeVisible();
  await expect(page.locator('[aria-label="Filter stashes"]')).toBeVisible();
});

test('a query on Branches badges Stashes and survives the tab switch', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch);
  await page.locator('[aria-label="Filter branches"]').fill('auth');

  const stashesTab = page.getByRole('button', { name: /^Stashes/ });
  await expect(stashesTab.locator('[data-testid="picker-tab-badge"]')).toHaveText('1');

  await stashesTab.click();
  await expect(page.locator('[aria-label="Filter stashes"]')).toHaveValue('auth');
  await expect(
    page.locator(
      '[data-testid="branch-section"][aria-label="Stashes"] [data-testid="stash-message"]',
    ),
  ).toHaveText('auth work');
});

test('the filter takes focus on open; ArrowDown enters the rows, ArrowUp returns', async ({
  relaunch,
}) => {
  const page = await openRefsPopover(relaunch);
  const filter = page.locator('[aria-label="Filter branches"]');
  await expect(filter).toBeFocused();

  await page.keyboard.press('ArrowDown');
  await expect(page.locator('[data-row-id="branch:refs/heads/main"]')).toBeFocused();

  await page.keyboard.press('ArrowUp');
  await expect(filter).toBeFocused();
});

// Contract git-stash. Backend half: gitflow TestCheckoutDirtyAutostash. The picker lists the
// auto-stash under Stashes.
test('contract: the Stashes tab lists the entry an auto-stash leaves', async ({ relaunch }) => {
  const list = contract<{ entries: { message: string; branch: string }[] }>(
    'git-stash',
    'git:stash.list#autostash',
  );
  const [entry] = list.entries;
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: { ...PICKER_RESULTS, 'stash.list': list },
  });
  await expect(
    page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`),
  ).toBeVisible();
  await page.locator('[data-testid="branch-trigger"]').click();
  await page.getByRole('button', { name: /^Stashes/ }).click();
  await expect(
    page.locator(
      '[data-testid="branch-section"][aria-label="Stashes"] [data-testid="stash-message"]',
    ),
  ).toHaveText(entry.message.replace(/^On [^:]+: /, ''));
});

const branchRow = 'feature-auth';

test('keys alone walk the branches, open a row menu and check a branch out', async ({
  relaunch,
}) => {
  const page = await openRefsPopover(relaunch);
  const row = page.locator(`[data-row-id="branch:refs/heads/${branchRow}"]`);
  await expect(page.locator('[aria-label="Filter branches"]')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(row).toBeFocused();

  await page.keyboard.press('Shift+F10');
  await expect(page.locator('[data-testid="menu-item-renameRef"]')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(row).toBeFocused();

  await page.keyboard.press('Enter');
  await expect
    .poll(async () => gitStreamParams(page, 'preflight.checkout'))
    .toEqual([expect.objectContaining({ target: branchRow })]);
});

test('a branch row carries its pull request and where it is checked out', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch, {
    'refs.list': {
      ...PICKER_RESULTS['refs.list'],
      branches: [refRow('main'), refRow(branchRow, { checkedOutIn: '/tmp/port-wt' })],
    },
    'branch.changeRequestIndex': {
      complete: true,
      syncedAt: 1,
      branches: [
        {
          name: branchRow,
          changeRequest: {
            number: 42,
            title: 'Add login',
            url: 'https://github.com/acme/widgets/pull/42',
            state: 'open',
            headRef: branchRow,
            headSha: SHA_A,
            baseRef: 'main',
            updatedAt: 0,
          },
        },
      ],
    },
    'branch.syncChangeRequests': {},
    'changeRequest.browserUrl': { url: null },
  });
  const row = page.locator(`[data-row-id="branch:refs/heads/${branchRow}"]`);
  await expect(row.locator('[data-kira-tip="Checked out in /tmp/port-wt"]')).toHaveText('Worktree');

  await row.getByRole('button', { name: '#42' }).click();
  await expect(page.locator('[data-testid="branch-trigger-content"]')).toHaveCount(0);
  await expect
    .poll(async () => gitStreamParams(page, 'changeRequest.browserUrl'))
    .toEqual([{ repoId: PORT_REPO.repoId, number: 42 }]);
});

for (const [action, id] of [
  ['Check out', 'checkoutRef'],
  ['Review', 'reviewBranch'],
]) {
  test(`${action} from a branch row menu closes the popover`, async ({ relaunch }) => {
    const page = await openRefsPopover(relaunch);
    const row = page.locator(`[data-row-id="branch:refs/heads/${branchRow}"]`);
    await row.getByRole('button', { name: 'More actions' }).click();
    await page.locator(`[data-testid="menu-item-${id}"]`).click();
    await expect(page.locator('[data-testid="branch-trigger-content"]')).toHaveCount(0);
  });
}

test('Show changes from a stash row menu closes the popover', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch);
  await page.getByRole('button', { name: /^Stashes/ }).click();
  const [entry] = PICKER_RESULTS['stash.list'].entries;
  const row = page.locator(`[data-row-id="stash:${entry.sha}"]`);
  await row.getByRole('button', { name: 'More actions' }).click();
  await page.locator('[data-testid="menu-item-stashShow"]').click();
  await expect(page.locator('[data-testid="branch-trigger-content"]')).toHaveCount(0);
});

test('Rename on a branch row edits the name in place', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch, {
    'op.run': { ok: true, head: { kind: 'branch', name: 'main' }, inProgress: null },
  });
  const row = page.locator(`[data-row-id="branch:refs/heads/${branchRow}"]`);
  await row.getByRole('button', { name: 'More actions' }).click();
  await page.locator('[data-testid="menu-item-renameRef"]').click();

  const field = page.locator('[data-testid="branch-rename-input"]');
  await expect(field).toHaveValue(branchRow);
  await field.fill('feature-login');
  await field.press('Enter');

  await expect
    .poll(async () => gitStreamParams(page, 'op.run'))
    .toEqual([
      expect.objectContaining({
        op: expect.objectContaining({
          kind: 'branchRename',
          from: branchRow,
          to: 'feature-login',
        }),
      }),
    ]);
});

test('a tag row says what kind it is, its subject and its commit', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch, {
    'refs.list': {
      ...PICKER_RESULTS['refs.list'],
      tags: [
        refRow('v1', { refname: 'refs/tags/v1', kind: 'tag' }),
        refRow('v2', {
          refname: 'refs/tags/v2',
          kind: 'tag',
          peeledObjectId: SHA_B,
          annotation: { tagger: 'Fake Author', date: 0, subject: 'Release two', body: '' },
        }),
      ],
    },
  });
  await page.getByRole('button', { name: /^Tags/ }).click();

  const light = page.locator('[data-row-id="tag:refs/tags/v1"]');
  await expect(light).toContainText('Lightweight');
  await expect(light).toContainText(SHA_A.slice(0, 7));
  const annotated = page.locator('[data-row-id="tag:refs/tags/v2"]');
  await expect(annotated).toContainText('Annotated');
  await expect(annotated).toContainText('Release two');
  await expect(annotated.locator(`[data-kira-tip="Release two"]`)).toBeVisible();
  await expect(annotated).toContainText(SHA_B.slice(0, 7));
});

test('a stash row names its entry, origin, auto flag, untracked flag and file count', async ({
  relaunch,
}) => {
  const [entry] = PICKER_RESULTS['stash.list'].entries;
  const page = await openRefsPopover(relaunch, {
    'stash.list': {
      entries: [
        {
          ...entry,
          message: 'On feature-auth: auto-stash: checkout main',
          branch: branchRow,
          fileCount: 3,
          includedUntracked: true,
        },
      ],
    },
  });
  await page.getByRole('button', { name: /^Stashes/ }).click();

  const row = page.locator(`[data-row-id="stash:${entry.sha}"]`);
  await expect(row).toContainText('stash@{0}');
  await expect(row).toContainText(`Auto`);
  await expect(row.locator(`[data-kira-tip="Stashed from ${branchRow}"]`)).toHaveText(branchRow);
  await expect(row.locator('[data-kira-tip="Includes untracked files."]')).toHaveText('-u');
  await expect(row).toContainText('3 files');
  await expect(row).toHaveAttribute('data-kira-tip', `Base: ${SHA_A.slice(0, 7)} A commit`);
});

test('New worktree on a remote branch proposes its local name', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch, {
    'refs.list': {
      ...PICKER_RESULTS['refs.list'],
      remoteBranches: [
        refRow('origin/topic', { refname: 'refs/remotes/origin/topic', kind: 'remoteBranch' }),
      ],
    },
    'worktree.list': { worktrees: [] },
  });
  const row = page.locator('[data-row-id="remote:refs/remotes/origin/topic"]');
  await row.getByRole('button', { name: 'More actions' }).click();
  await page.locator('[data-testid="menu-item-createWorktreeHere"]').click();
  await expect(page.getByRole('textbox', { name: 'New branch name' })).toHaveValue('topic');
});
