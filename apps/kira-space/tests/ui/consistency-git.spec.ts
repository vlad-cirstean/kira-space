import { buildPackedChunk } from '@kira/git-core/testing/packedChunk';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import {
  COMMIT_DETAIL,
  openCommitDetail,
  openPortGraph,
  openReviewListing,
  PICKER_RESULTS,
  PORT_REPO,
  refRow,
  rootRow,
  SHA_A,
  singleRowChunks,
} from './support/gitUiPortFixtures';
import { buildGraphStreamChunk } from './support/graphStreamFixture';

// Shared git behaviours (short SHA, capped lists, icons, menus, ages, catalog text); Go suites hold
// the backend side.

const tid = (page: UiPage, id: string) => page.locator(`[data-testid="${id}"]`);
const firstRow = (page: UiPage) =>
  page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`);

test('short SHA is 7 characters in the commit meta', async ({ relaunch }) => {
  const page = await openCommitDetail(relaunch);
  await expect(tid(page, 'commit-meta-sha')).toHaveText(SHA_A.slice(0, 7));
});

test('short SHA is 7 characters in the review row', async ({ relaunch }) => {
  const review = await openReviewListing(relaunch);
  const row = review.locator(`[data-testid="review-row-${SHA_A}"]`);
  await expect(row).toContainText(SHA_A.slice(0, 7));
  await expect(row).not.toContainText(SHA_A.slice(0, 8));
});

test('the tag list caps at 50 and Show more reveals the next page', async ({ relaunch }) => {
  const tags = Array.from({ length: 60 }, (_, i) =>
    refRow(`t${String(i).padStart(2, '0')}`, { refname: `refs/tags/t${i}`, kind: 'tag' }),
  );
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: {
      ...PICKER_RESULTS,
      'refs.list': { ...PICKER_RESULTS['refs.list'], tags },
    },
  });
  await expect(firstRow(page)).toBeVisible();
  await tid(page, 'branch-trigger').click();
  await page.getByRole('button', { name: /^Tags/ }).click();

  const rows = page.locator('[data-row-id^="tag:"]');
  await expect(rows).toHaveCount(50);
  await page.getByRole('button', { name: 'Show more (10 remaining)' }).click();
  await expect(rows).toHaveCount(60);
  await expect(page.getByRole('button', { name: /Show more/ })).toHaveCount(0);
});

test('commit row menu offers New branch…', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: PICKER_RESULTS,
  });
  await firstRow(page).click({ button: 'right' });
  await expect(tid(page, 'menu-item-createBranchHere')).toHaveText('New branch…');
});

test('a dirty git dialog asks before Esc discards it', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: PICKER_RESULTS,
  });
  await firstRow(page).click({ button: 'right' });
  await tid(page, 'menu-item-createBranchHere').click();
  const dialog = page.getByRole('dialog', { name: 'Create branch' });
  await dialog.getByRole('textbox').first().fill('feature/x');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Discard unsaved edits' })).toBeVisible();
  await expect(
    page.getByRole('dialog', { name: 'Create branch', includeHidden: true }),
  ).toBeVisible();
});

test('the push menu offers Force push…', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: {
      ...PICKER_RESULTS,
      'refs.list': {
        ...PICKER_RESULTS['refs.list'],
        branches: [
          refRow('main', { upstream: 'refs/remotes/origin/main', track: { ahead: 0, behind: 0 } }),
        ],
        remoteBranches: [
          refRow('origin/main', {
            refname: 'refs/remotes/origin/main',
            kind: 'remoteBranch',
            isHead: false,
          }),
        ],
        head: { kind: 'branch', name: 'main' },
      },
      'status.get': {
        head: { kind: 'branch', name: 'main' },
        upstream: { name: 'origin/main', ahead: 0, behind: 0 },
        counts: { staged: 0, unstaged: 0, untracked: 0, unmerged: 0 },
        isClean: true,
        dirtyPaths: [],
        dirtyTruncated: false,
        inProgress: null,
        autoFetch: null,
      },
    },
  });
  await expect(firstRow(page)).toBeVisible();
  await tid(page, 'push-overflow-trigger').click();
  await expect(page.getByRole('menuitem', { name: 'Force push…' })).toBeVisible();
});

test('the graph date column shows a compact age from the format catalog', async ({ relaunch }) => {
  const timestamp = Math.floor(Date.now() / 1000) - 330;
  const chunk = buildGraphStreamChunk(
    PORT_REPO.repoId,
    0,
    buildPackedChunk([rootRow(SHA_A, 'A commit')], {
      from: 0,
      dictionary: ['Fake Author', 'fake@example.com'],
      timestamp,
    }),
    { exhausted: true, remaining: 0 },
  );
  const page = await openPortGraph(relaunch, { chunks: [chunk], results: PICKER_RESULTS });
  // The date cell drops at this width; the row label carries the compact age.
  await expect(firstRow(page)).toHaveAttribute('aria-label', 'A commit, Fake Author, 5m');
});

test('an empty tag name shows the catalog error', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: { ...PICKER_RESULTS, 'commit.detail': COMMIT_DETAIL },
  });
  await firstRow(page).click({ button: 'right' });
  await tid(page, 'menu-item-createTagHere').click();

  const name = page.getByRole('dialog').getByRole('textbox').first();
  await name.fill('v1');
  await name.fill('');

  await expect(page.getByRole('dialog')).toContainText('Name can’t be empty.');
});

test('row remove buttons use codicons: worktree trash', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: {
      ...PICKER_RESULTS,
      'worktree.list': {
        worktrees: [
          ...PICKER_RESULTS['worktree.list'].worktrees,
          {
            ...PICKER_RESULTS['worktree.list'].worktrees[0],
            path: '/tmp/port-repo-wt',
            branch: 'refs/heads/wt',
            isMain: false,
            isCurrent: false,
          },
        ],
      },
    },
  });
  await expect(firstRow(page)).toBeVisible();
  await tid(page, 'branch-trigger').click();

  await page.getByRole('button', { name: /^Worktrees/ }).click();
  await expect(
    page.getByRole('button', { name: 'Remove worktree' }).locator('.codicon-trash'),
  ).toBeVisible();
});
