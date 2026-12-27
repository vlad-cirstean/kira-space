import {
  expectCatalogText,
  setPseudoLocale,
} from '../../../../packages/workbench/src/testing/ui/copyCoverage';
import { expect, part, test, type UiPage } from './fixtures';
import {
  COMMIT_DETAIL,
  openPortGraph,
  openReviewListing,
  PICKER_RESULTS,
  type Relaunch,
  refRow,
  rootRow,
  SHA_A,
  SHA_B,
  singleRowChunks,
} from './support/gitUiPortFixtures';

const GIT_DATA = [
  /\b(port-repo|feature-auth|feature\/example|main|origin|v1)\b/,
  /\/tmp\/|\.git\b/,
  /[0-9a-f]{7,40}/,
  /Fake (Author|Committer)|@example\.com|Jane Coauthor/,
  /A commit|auth work|a\.ts|README|example\.ts|src\//,
  /Paragraph \d|This paragraph exists|Co-authored-by|Signed-off-by/,
  /\bago\b|\d{4}|\bnow\b|\b\d+\s?(second|minute|hour|day|month|year)s?\b/,
  /^\s*[+-]?\d+\s*$/,
  // Compact ages (`2y`); `connection-state` is a text hook the e2e specs wait on.
  /^\d+[smhdwy]$/,
  /^(connecting|connected|error)$/,
  /^tmp\/$/,
  /^src$/,
];

const tid = (page: UiPage, id: string) => page.locator(`[data-testid="${id}"]`);
const gridRow = (page: UiPage) =>
  page.locator(`[data-testid="commit-grid"] ${part('grid-row')}[data-row="0"]`);

const STATUS = {
  head: { kind: 'branch', name: 'main' },
  upstream: { name: 'origin/main', ahead: 0, behind: 0 },
  counts: { staged: 0, unstaged: 1, untracked: 0, unmerged: 0 },
  isClean: false,
  dirtyPaths: ['a.ts'],
  dirtyTruncated: false,
  inProgress: null,
  autoFetch: null,
};

const REFS = {
  branches: [
    refRow('main', {
      upstream: 'refs/remotes/origin/main',
      track: { ahead: 0, behind: 0, name: 'origin/main' },
    }),
    refRow('feature-auth'),
  ],
  remoteBranches: [
    refRow('origin/main', {
      refname: 'refs/remotes/origin/main',
      kind: 'remoteBranch',
      isHead: false,
    }),
  ],
  tags: [refRow('v1', { refname: 'refs/tags/v1', kind: 'tag' })],
  head: { kind: 'branch', name: 'main' },
};

const SETTINGS = {
  'kiraSpace.graph.pageSize': 500,
  'kiraSpace.graph.scope': 'all',
  'kiraSpace.stash.showInGraph': true,
  'kiraSpace.stash.includeUntracked': false,
  'kiraSpace.review.baseCandidates': ['main'],
  'kiraSpace.pull.strategy': 'auto',
  'kiraSpace.gitHost.provider': 'auto',
  'kiraSpace.worktree.prepareScript': '',
  'kiraSpace.worktree.basePath': '',
  'kiraSpace.checkout.autoStash': true,
};

const RESULTS = {
  ...PICKER_RESULTS,
  'commit.detail': COMMIT_DETAIL,
  'refs.list': REFS,
  'status.get': STATUS,
  'repoSettings.get': SETTINGS,
  'preflight.checkout': {
    target: { kind: 'sha', name: SHA_A },
    detaches: true,
    createsTracking: undefined,
    carried: [],
    blockers: [{ kind: 'blockedByTracked', paths: ['a.ts'] }],
    verdict: 'blocked',
    routes: ['discard', 'stashAndCarry'],
  },
  'preflight.worktreeAdd': {
    path: '/tmp/port-repo-worktree',
    mode: 'detach',
    branch: undefined,
    blockers: [],
    notes: [],
    verdict: 'clean',
    routes: [],
  },
  'remote.pushPreflight': {
    upstream: 'origin/main',
    wouldSetUpstream: false,
    ahead: 0,
    behind: 2,
    remoteTip: SHA_B,
    protectedBy: null,
    fastForward: false,
    resolvedBranch: 'main',
  },
  'gitHost.providers': { providers: [] },
  'remote.pullPreflight': {
    strategy: 'merge',
    source: 'default',
    rebaseMerges: false,
    upstream: 'origin/main',
    ahead: 0,
    behind: 1,
    dirty: true,
    routes: [],
    blockers: ['dirtyNonFastForward'],
  },
};

const DECORATED_ROW = rootRow(SHA_A, 'A commit', {
  decoration: [
    { kind: 'branch', name: 'main', isHead: true, ...{ index: 0 } },
    { kind: 'branch', name: 'feature-auth', isHead: false, ...{ index: 0 } },
  ],
});

async function openGraph(relaunch: Relaunch): Promise<UiPage> {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([DECORATED_ROW]),
    results: RESULTS,
  });
  await expect(gridRow(page)).toBeVisible();
  await setPseudoLocale(page);
  return page;
}

async function openCommitMenu(page: UiPage): Promise<void> {
  await gridRow(page).locator('[data-testid="message-subject"]').click({ button: 'right' });
  await expect(tid(page, 'context-menu')).toBeVisible();
}

async function expectDialogCatalog(page: UiPage): Promise<void> {
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expectCatalogText(dialog, { allow: GIT_DATA });
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
}

test('graph toolbar uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await expect(tid(page, 'fetch-button')).toBeVisible();
  await expectCatalogText(page.locator('[role="toolbar"]'), { allow: GIT_DATA });
});

test('branch picker tabs and row menu use catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await tid(page, 'branch-trigger').click();
  const picker = page.getByRole('dialog');
  await expect(picker).toBeVisible();
  const tabs = tid(page, 'branch-tabs').getByRole('button', { includeHidden: true });
  await expect(tabs).toHaveCount(4);
  for (let i = 0; i < 4; i++) {
    await tabs.nth(i).click();
    await expectCatalogText(picker, { allow: GIT_DATA });
  }

  await tabs.nth(0).click();
  await page
    .locator('[data-row-id="branch:refs/heads/feature-auth"]')
    .getByRole('button', { name: /More actions/ })
    .click();
  await expect(tid(page, 'context-menu')).toBeVisible();
  await expectCatalogText(tid(page, 'context-menu'), { allow: GIT_DATA });
});

test('commit detail and the row menus use catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await gridRow(page).locator('[data-testid="message-subject"]').click();
  await expect(tid(page, 'meta-subject')).toBeVisible();
  await expectCatalogText(tid(page, 'detail-region'), { allow: GIT_DATA });

  await openCommitMenu(page);
  await expectCatalogText(tid(page, 'context-menu'), { allow: GIT_DATA });
  await page.keyboard.press('Escape');

  await gridRow(page)
    .locator('[data-ref-kind="branch"][data-ref-name="feature-auth"]')
    .click({ button: 'right' });
  await expect(tid(page, 'context-menu')).toBeVisible();
  await expectCatalogText(tid(page, 'context-menu'), { allow: GIT_DATA });
});

for (const item of [
  'createBranchHere',
  'createTagHere',
  'createWorktreeHere',
  'checkoutDetached',
]) {
  test(`commit menu ${item} dialog uses catalog text`, async ({ relaunch }) => {
    const page = await openGraph(relaunch);

    await openCommitMenu(page);
    await tid(page, `menu-item-${item}`).click();
    await expectDialogCatalog(page);
  });
}

test('rename dialog from a ref badge uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await gridRow(page)
    .locator('[data-ref-kind="branch"][data-ref-name="feature-auth"]')
    .click({ button: 'right' });
  await tid(page, 'menu-item-renameRef').click();
  await expectDialogCatalog(page);
});

test('stash dialog uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await tid(page, 'stash-changes-button').click();
  const code = page.getByRole('dialog').locator('[data-testid="checkbox-code"]');
  await expect(code).toHaveText(['-u', '--keep-index']);
  await expectDialogCatalog(page);
});

test('repository settings dialog uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await tid(page, 'repo-settings-button').click();
  await expectDialogCatalog(page);
});

test('pull dialog uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await tid(page, 'pull-button').click();
  await expectDialogCatalog(page);
});

test('force push dialog uses catalog text', async ({ relaunch }) => {
  const page = await openGraph(relaunch);

  await tid(page, 'push-overflow-trigger').click();
  await page.getByRole('menuitem').first().click();
  await expectDialogCatalog(page);
});

test('review view uses catalog text', async ({ relaunch }) => {
  const page = await openReviewListing(relaunch);
  await setPseudoLocale(page);

  const host = tid(page, 'repo-review-host');
  await expect(host).toBeVisible();
  await expectCatalogText(host, { allow: GIT_DATA });
});
