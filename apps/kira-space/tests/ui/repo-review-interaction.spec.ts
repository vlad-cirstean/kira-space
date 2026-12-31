import { expect, part, type Relaunch, scroll, test, type UiPage } from './fixtures';
import { installClipboardSpy, lastClipboardWrite } from './studio/support/clipboard';
import { contract } from './support/contract';
import { gitStreamParams } from './support/gitStreamMock';
import {
  BASE_RESULTS,
  COMMIT_DETAIL,
  manyRowShas,
  manyRows,
  oneChunk,
  openPortGraph,
  openReviewListing,
  PICKER_RESULTS,
  PORT_CONTROL,
  PORT_REPO,
  REVIEW_BRANCH,
  REVIEW_FILE_FULL,
  REVIEW_FILE_NONE,
  REVIEW_FILE_PARTIAL,
  REVIEW_RESULTS,
  rootRow,
  SHA_A,
  singleRowChunks,
} from './support/gitUiPortFixtures';
import { restoredRepoTabs } from './support/repoFiles';

// The review sidebar inside Space: row gestures, host-answered actions, the Files pane checkbox.

const reviewRow = (p: UiPage, sha = SHA_A) => p.locator(`[data-testid="review-row-${sha}"]`);
const tabOfKind = (p: UiPage, kind: string) =>
  p.locator(`[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="${kind}"]`);
const base = (name: string) => name.split('/').pop();

test('the review sidebar names its repository above the base selector', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await expect(
    page.locator('[data-testid="repo-review-host"] [data-testid="git-view-head-name"]'),
  ).toContainText(PORT_REPO.name);
});

test('clicking a file inside an expanded commit does not collapse the row', async ({
  relaunch,
}) => {
  const page = await openReviewListing(relaunch);
  const row = reviewRow(page);
  await row.locator('[data-testid="review-row-header"]').click();
  await expect(row).toHaveAttribute('aria-expanded', 'true');

  await row.locator('[data-testid="file-tree-row"]', { hasText: 'example.ts' }).click();

  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await expect(row.locator('[data-testid="file-tree"]')).toBeVisible();
});

test('Open all changes on a collapsed row opens one multi-diff tab and leaves the row collapsed', async ({
  relaunch,
}) => {
  const page = await openReviewListing(relaunch);
  const row = reviewRow(page);
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await row.hover();
  await row.locator('[aria-label="Open all changes"]').click();

  await expect(tabOfKind(page, 'repo-multi-diff')).toHaveCount(1);
  await expect(row).toHaveAttribute('aria-expanded', 'false');
});

test('Open in graph activates the graph tab on that commit', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  const row = reviewRow(page);
  await row.hover();
  await row.locator('[aria-label="Open in graph"]').click();

  await expect(tabOfKind(page, 'repo-graph')).toHaveAttribute('data-active', 'true');
  await expect(
    page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`),
  ).toBeVisible();
});

test('the Files pane says what the open diff compares', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch, {
    results: {
      'review.fileDiff': {
        path: REVIEW_FILE_NONE,
        deltaSource: 'noSnapshot',
        body: { kind: 'binary' },
        reviewedRanges: [],
        lineCount: 0,
        reviewedAtSha: null,
      },
    },
  });
  await page.locator('[data-testid="review-toolbar"] [data-testid="review-pane-files"]').click();
  const note = page.getByText('Never reviewed, showing the full range diff');
  await expect(note).toHaveCount(0);
  await page
    .locator('[data-testid="review-files-tree"] [data-testid="file-tree-row"]', {
      hasText: base(REVIEW_FILE_NONE),
    })
    .click();
  await expect(note).toBeVisible();
});

test('the Files pane reviewed control is a checkbox with three states', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await page.locator('[data-testid="review-toolbar"] [data-testid="review-pane-files"]').click();

  const box = (path: string) =>
    page
      .locator('[data-testid="review-files-tree"] [data-testid="file-tree-row"]', {
        hasText: base(path),
      })
      .locator('[role="checkbox"]');
  await expect(box(REVIEW_FILE_NONE)).toHaveAttribute('aria-checked', 'false');
  await expect(box(REVIEW_FILE_PARTIAL)).toHaveAttribute('aria-checked', 'mixed');
  await expect(box(REVIEW_FILE_FULL)).toHaveAttribute('aria-checked', 'true');
});

test('Space on the focused reviewed checkbox marks the file', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await page.locator('[data-testid="review-toolbar"] [data-testid="review-pane-files"]').click();
  const box = page
    .locator('[data-testid="review-files-tree"] [data-testid="file-tree-row"]', {
      hasText: base(REVIEW_FILE_NONE),
    })
    .locator('[role="checkbox"]');
  await box.focus();
  await page.keyboard.press('Space');

  await expect
    .poll(async () =>
      (await gitStreamParams(page, 'review.mark')).map((p) => (p as { path: string }).path),
    )
    .toEqual([REVIEW_FILE_NONE]);
});

test('the back button returns to branch selection', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await expect(page.locator('[data-testid="review-no-branch"]')).toHaveCount(0);
  await page.locator('[data-testid="review-back-button"]').click();
  await expect(page.locator('[data-testid="review-no-branch"]')).toBeVisible();
});

test('keys alone expand and collapse a commit row', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  const row = reviewRow(page);
  await row.focus();
  await page.keyboard.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Escape');
  await expect(row).toHaveAttribute('aria-expanded', 'false');
});

test('a commit row menu copies the SHA and the message', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await installClipboardSpy(page);
  const row = reviewRow(page);
  const copySha = page.locator('[data-testid="menu-item-copySha"]');
  const copyMessage = page.locator('[data-testid="menu-item-copyMessage"]');

  await row.click({ button: 'right' });
  await expect(copySha).toContainText('Copy SHA');
  await expect(copyMessage).toContainText('Copy commit message');
  await copySha.click();
  await expect.poll(() => lastClipboardWrite(page)).toBe(SHA_A);

  await row.focus();
  await page.keyboard.press('Shift+F10');
  await copyMessage.click();
  await expect.poll(() => lastClipboardWrite(page)).toBe(COMMIT_DETAIL.subject);
  await expect(row).toHaveAttribute('aria-expanded', 'false');
});

test('600 commits mount only the viewport rows; End scrolls to and focuses the last', async ({
  relaunch,
}) => {
  const total = 600;
  const page = await openReviewListing(relaunch, { chunks: oneChunk(manyRows(total)) });
  const rows = page.locator(
    '[data-testid^="review-row-"]:not([data-testid$="-header"]):not([data-testid$="-actions"])',
  );
  await expect(reviewRow(page, manyRowShas(0))).toBeVisible();
  expect(await rows.count()).toBeLessThan(100);

  await reviewRow(page, manyRowShas(0)).focus();
  await page.keyboard.press('End');
  const last = reviewRow(page, manyRowShas(total - 1));
  await expect(last).toBeVisible();
  await expect(last).toBeFocused();
  expect(await rows.count()).toBeLessThan(100);
});

test('the focused commit row stays mounted and keyboard navigation works after a wheel scroll', async ({
  relaunch,
}) => {
  const total = 600;
  const page = await openReviewListing(relaunch, { chunks: oneChunk(manyRows(total)) });
  const first = reviewRow(page, manyRowShas(0));
  await expect(first).toBeVisible();
  await expect(first).toHaveAttribute('aria-setsize', String(total));
  await expect(first).toHaveAttribute('aria-posinset', '1');

  await first.focus();
  await scroll(page.locator('[role="tree"][aria-label="Commits"]').first()).to({ top: 20000 });
  await expect(reviewRow(page, manyRowShas(455))).toBeAttached();
  await expect(first).toBeFocused();

  await page.keyboard.press('ArrowDown');
  await expect(reviewRow(page, manyRowShas(1))).toBeFocused();
});

test('Review branch changes from the picker opens the Review tab on that branch', async ({
  relaunch,
}) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: { ...PICKER_RESULTS, ...REVIEW_RESULTS, 'refs.list': PICKER_RESULTS['refs.list'] },
  });
  await expect(
    page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`),
  ).toBeVisible();
  await page.locator('[data-testid="branch-trigger"]').click();
  await page
    .locator('[data-row-id="branch:refs/heads/feature-auth"]')
    .getByRole('button', { name: 'More actions' })
    .click();
  await page.getByText('Review branch changes').click();

  await expect(page.locator('[data-testid="review-branch-name"]')).toHaveText('feature-auth');
});

// Contract git-review. Backend half: reviewflow TestReviewSessionRoundTrip. Returned comments show
// in Review without opening the graph tab.
test('contract: stored review comments come back in the Review pane', async ({ relaunch }) => {
  const list = contract<{ comments: { body: string }[] }>(
    'git-review',
    'git:review.comment.list#after-restart',
  );
  const page = await openReviewListing(relaunch, { results: { 'review.comment.list': list } });
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator('[data-testid="review-pane-comments"]').click();
  await expect(host.getByText(list.comments[0].body)).toBeVisible();
});

test('the Review pane words each comment state, folds the resolved and toggles them', async ({
  relaunch,
}) => {
  const base = {
    path: 'src/a.ts',
    anchor: 'exact',
    anchorSha: SHA_A,
    createdAt: 1,
    sentAt: 1,
    origin: 'commit',
  };
  const comments = [
    {
      ...base,
      id: '1',
      range: { start: 3, end: 3 },
      body: 'Rename it.',
      kind: 'change',
      state: 'addressed',
      replies: [{ id: 'r3', author: 'agent', body: 'Renamed.', at: 2 }],
    },
    {
      ...base,
      id: '2',
      range: { start: 9, end: 9 },
      body: 'Why cents?',
      kind: 'question',
      state: 'open',
      replies: [],
    },
  ];
  const page = await openReviewListing(relaunch, {
    results: {
      'review.comment.list': { at: SHA_A, comments },
      'review.comment.setState': { changed: true },
    },
  });
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator('[data-testid="review-pane-comments"]').click();
  const chips = host.locator('[data-testid="review-comment-chips"]');
  // Resolved rows wait in a closed group under the rest.
  await expect(chips).toHaveText(['Question · Sent']);
  const resolved = host.locator('[data-testid="review-comments-resolved"]');
  await resolved.click();
  await expect(resolved).toContainText('Resolved · 1');
  await expect(chips).toHaveText(['Question · Sent', 'Change · Resolved']);
  await expect(host.locator('[data-testid="review-comment-reply"]')).toHaveText(/Agent.*Renamed\./);

  await host.locator('[data-testid="review-comment-state-2"]').click();
  await host.locator('[data-testid="review-comment-state-1"]').click();
  await expect
    .poll(() => gitStreamParams(page, 'review.comment.setState'))
    .toEqual([
      expect.objectContaining({ id: '2', state: 'addressed' }),
      expect.objectContaining({ id: '1', state: 'open' }),
    ]);
});

test('the Review pane warns on a comment whose lines are gone', async ({ relaunch }) => {
  const comment = {
    path: 'src/a.ts',
    anchorSha: SHA_A,
    createdAt: 1,
    sentAt: 1,
    origin: 'commit',
    kind: 'change',
    state: 'open',
    replies: [],
  };
  const comments = [
    { ...comment, id: '1', range: { start: 3, end: 3 }, body: 'Gone.', anchor: 'removed' },
    { ...comment, id: '2', range: { start: 9, end: 9 }, body: 'Rewritten.', anchor: 'stale' },
  ];
  const page = await openReviewListing(relaunch, {
    results: { 'review.comment.list': { at: SHA_A, comments } },
  });
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator('[data-testid="review-pane-comments"]').click();
  await expect(host.locator('[data-kira-tip^="These lines no longer exist."]')).toHaveCount(1);
  await expect(host.locator('[data-kira-tip*="History was rewritten since."]')).toHaveCount(1);
});

async function openReviewBranch(page: UiPage) {
  await page.locator('[data-testid="git-panel-tab-review"]').click();
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator(`[data-testid="review-branch-option-${REVIEW_BRANCH}"]`).click();
  return host;
}

const portGraph = (relaunch: Relaunch, results: Record<string, unknown>) =>
  openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, COMMIT_DETAIL.subject)]),
    results: { ...REVIEW_RESULTS, ...results },
  });

test('showing the Comments pane reads again after a failed read', async ({ relaunch }) => {
  const comment = {
    id: '1',
    path: 'src/a.ts',
    range: { start: 3, end: 3 },
    body: 'Rename it.',
    kind: 'change',
    state: 'open',
    replies: [],
    anchor: 'exact',
    anchorSha: SHA_A,
    createdAt: 1,
    sentAt: 1,
    origin: 'commit',
  };
  const page = await openReviewListing(relaunch, {
    results: {
      'review.comment.list': {
        __sequence: [
          { __error: { code: 'git', message: 'boom' } },
          { at: SHA_A, comments: [comment] },
        ],
      },
    },
  });
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator('[data-testid="review-pane-comments"]').click();
  await expect(host.getByText('Rename it.')).toBeVisible();
});

test('a failed comparison offers Retry, which compares again', async ({ relaunch }) => {
  const page = await portGraph(relaunch, {
    'review.resolveBase': {
      __sequence: [
        { __error: { code: 'git', message: 'boom' } },
        REVIEW_RESULTS['review.resolveBase'],
      ],
    },
  });
  const host = await openReviewBranch(page);
  await host.locator('[data-testid="review-retry"]').click();
  await expect(host.locator('[data-testid^="review-row-"]').first()).toBeVisible();
});

test('the base picker offers the suggested bases and says why the base was chosen', async ({
  relaunch,
}) => {
  const page = await portGraph(relaunch, {
    'review.resolveBase': {
      ...REVIEW_RESULTS['review.resolveBase'],
      candidates: [{ ref: 'release', kind: 'branch', reason: 'upstream' }],
    },
  });
  const host = await openReviewBranch(page);
  const picker = host.locator('[data-testid="base-selector"]');
  await expect(picker).toContainText('Default branch');
  await picker.click();
  await page
    .locator('[data-testid="base-selector-content"]')
    .getByRole('option', { name: /release/ })
    .click();
  await expect(page.locator('[data-testid="base-selector-content"]')).toHaveCount(0);
  await expect
    .poll(async () => (await gitStreamParams(page, 'review.resolveBase')).at(-1))
    .toMatchObject({ base: 'release' });
});

test('a kept review comes back with its filter and diff mode', async ({ relaunch }) => {
  const tabs = restoredRepoTabs(PORT_REPO.id, [], true);
  const graph = (tabs.response as { state: Record<string, unknown> }[])[0];
  graph.state.reviewSession = {
    branch: REVIEW_BRANCH,
    baseOverride: null,
    pane: 'files',
    listMode: 'tree',
    filter: 'kept-filter',
    diffMode: 'range',
  };
  const { window: page } = await relaunch({
    control: [...PORT_CONTROL, tabs],
    gitStream: {
      repoId: PORT_REPO.repoId,
      extraResults: { ...BASE_RESULTS, ...REVIEW_RESULTS },
      graphStreamChunks: singleRowChunks([rootRow(SHA_A, COMMIT_DETAIL.subject)]),
    },
  });
  await page.locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`).click();
  await page.locator('[data-testid="git-panel-tab-review"]').click();
  const host = page.locator('[data-testid="repo-review-host"]');
  await host.locator('[data-testid="review-filter-toggle"]').click();
  const filter = host.locator('[data-testid="review-file-filter"]');
  await expect(filter).toHaveValue('kept-filter');
  await filter.fill('');
  await host
    .locator('[data-testid="review-files-tree"] [data-testid="file-tree-row"]', {
      hasText: base(REVIEW_FILE_PARTIAL),
    })
    .click();
  await expect
    .poll(async () => (await gitStreamParams(page, 'review.fileDiff')).at(-1))
    .toMatchObject({ mode: 'range' });
});

test('a repository that fails to open says so in the review view and offers Retry', async ({
  relaunch,
}) => {
  const failure = { __error: { code: 'internal', message: 'repository is locked' } };
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: { 'repo.open': failure, 'repo.list': failure },
  });
  await page.locator('[data-testid="git-panel-tab-review"]').click();
  const host = page.locator('[data-testid="repo-review-host"]');
  await expect(host.locator('[data-testid="boot-error"]')).toContainText(
    'Couldn’t load the repository: ',
  );
  await expect(host.locator('[data-testid="boot-retry"]')).toHaveText('Retry');
});
