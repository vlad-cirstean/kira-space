import type { Locator } from '@playwright/test';
import type { ConnectionSummary } from '@shared/domain/connection';
import { expect, studioTest, test } from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { gotoAdeRepos, hueBand } from './support/adeV2';
import { installGitStreamMock } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import { restoredRepoTabs } from './support/repoFiles';

// P767: one colour band across modules. Repo, worktree, script and nav rows and repo tabs share one
// ground (the hue's rest band, hover band on the active tab), and no rail, bar or dot remains. File
// name kept for history.

const REPO = {
  id: 'repo-rail-1',
  name: 'rail-repo',
  root: '/tmp/rail-repo',
  repoId: '/tmp/rail-repo',
  sortOrder: 1,
  color: 'cyan',
  createdAt: '2026-01-01T00:00:00.000Z',
};

const SCRIPT = {
  id: 'script-rail',
  name: 'Rail script',
  command: 'npm run dev',
  workingDir: '',
  color: 'cyan',
  collection: '',
  sortOrder: 0,
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
};

const WORKTREE_LIST_RESULT = {
  worktrees: [
    {
      path: REPO.repoId,
      head: '0'.repeat(40),
      branch: 'refs/heads/main',
      isBare: false,
      isDetached: false,
      isMain: true,
      isCurrent: true,
      locked: null,
      prunable: null,
      openElsewhere: false,
    },
    {
      path: '/tmp/rail-repo-feature',
      head: '1'.repeat(40),
      branch: 'refs/heads/feature',
      isBare: false,
      isDetached: false,
      isMain: false,
      isCurrent: false,
      locked: null,
      prunable: null,
      openElsewhere: false,
    },
  ],
};

const paintOf = (el: Locator) => el.evaluate((n) => getComputedStyle(n).backgroundColor);

test('repo, worktree, script and nav rows and the repo tab share one band ground', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts' }]),
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
    ],
  });
  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': undefined,
    'worktree.list': WORKTREE_LIST_RESULT,
  });
  const sky = hueBand('sky');

  const repoRow = page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`);
  // Active repo row: selected on the band is the hover band plus the neutral ring.
  await page.mouse.move(2, 2);
  const repoPaint = await paintOf(repoRow);
  expect([sky.rest, sky.hover]).toContain(repoPaint);
  await expect(repoRow).toHaveAttribute('data-hue', 'sky');
  await expect(repoRow.locator('[data-testid="repo-rail"]')).toHaveCount(0);

  await repoRow.locator('[data-testid="repo-row-expand"]').click();
  const worktreeRow = page.locator('[data-testid="repo-worktree-row"]').first();
  expect([sky.rest, sky.hover]).toContain(await paintOf(worktreeRow));
  await expect(worktreeRow.locator('[data-testid="repo-worktree-rail"]')).toHaveCount(0);

  await gotoAdeRepos(page);
  const navRow = page.locator(`[data-testid="ade-repos-repo"][data-repo-id="${REPO.id}"]`);
  await expect(navRow).toHaveAttribute('data-hue', 'sky');
  expect([sky.rest, sky.hover]).toContain(await paintOf(navRow));
  await expect(navRow.locator('[data-testid="ade-repos-repo-rail"]')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await page.locator('[data-testid="mode-tab"][data-mode="automations"]').click();
  const scriptRow = page.locator(`[data-testid="script-${SCRIPT.id}"]`);
  await expect(scriptRow).toHaveAttribute('data-hue', 'sky');
  expect([sky.rest, sky.hover]).toContain(await paintOf(scriptRow));
  await expect(scriptRow.locator('[data-testid="script-rail"]')).toHaveCount(0);

  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();
  await repoRow.click();
  const tab = page.locator(
    '[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="repo-file"]',
  );
  await expect(tab).toHaveAttribute('data-color', 'cyan');
  await expect(tab).toHaveAttribute('data-hue', 'sky');
  // Rest band when idle, hover band when active or hovered; the legacy `cyan` name paints `sky`.
  expect([sky.rest, sky.hover]).toContain(await paintOf(tab));
});

test('a linked worktree tab takes its anchor repo colour', async ({ relaunch }) => {
  const worktree = {
    ...REPO,
    id: 'repo-rail-wt',
    name: 'rail-repo-feature',
    root: '/tmp/rail-repo-feature',
    repoId: '/tmp/rail-repo-feature',
    sortOrder: 2,
    color: 'amber',
  };
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO, worktree] },
      {
        channel: IPC.codeWorkspaceRepoWorktreeLinks,
        response: [
          { id: REPO.id, parentId: '' },
          { id: worktree.id, parentId: REPO.id },
        ],
      },
      { channel: IPC.codeWorkspaceImportRepo, args: { path: worktree.repoId }, response: worktree },
      restoredRepoTabs(worktree.id, [{ kind: 'repo-file', path: 'a.ts' }]),
    ],
  });
  await installGitStreamMock(page, REPO.repoId, {
    'repo.open': undefined,
    'worktree.list': WORKTREE_LIST_RESULT,
  });

  const repoRow = page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`);
  await repoRow.locator('[data-testid="repo-row-expand"]').click();
  await page
    .locator(`[data-testid="repo-worktree-row"][data-worktree-path="${worktree.repoId}"]`)
    .click();
  const tab = page.locator(
    '[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="repo-file"]',
  );
  await expect(tab).toHaveAttribute('data-color', 'cyan');
});

studioTest.describe('databases module', () => {
  // The Studio connection tree and the script rows share one band ground, no rail.

  const CONNECTION: ConnectionSummary = {
    file: 'fixture.yaml',
    id: 'conn-rail',
    name: 'Rail Conn',
    kind: 'postgres',
    color: 'cyan',
    mode: 'fields',
    readOnly: false,
    host: '127.0.0.1',
    port: 5432,
    database: 'testdb',
    username: 'testuser',
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
    explainThresholdRows: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    mcpReview: { read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' },
    mcpMaskedMode: 'inherit',
    mcpStatementTimeoutSec: 10,
    mcpTables: null,
    maskReviewOn: false,
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
  };

  function script(id: string, color: string, sortOrder: number) {
    return {
      id,
      name: `Script ${id}`,
      command: 'npm run dev',
      workingDir: '/tmp/demo-repo',
      color,
      collection: '',
      sortOrder,
      createdAt: '2026-01-01T00:00:00.000Z',
      updatedAt: '2026-01-01T00:00:00.000Z',
    };
  }

  studioTest('tree and script rows share one band ground', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [
        { channel: IPC.connectionsList, response: [CONNECTION] },
        {
          channel: IPC.customScriptsList,
          response: { collections: [], scripts: [script('a', 'cyan', 0), script('b', 'none', 1)] },
        },
      ],
    });
    const sky = hueBand('sky');

    const treeRow = page
      .locator('[data-testid="tree-row"][data-kind="connection"]')
      .filter({ hasText: CONNECTION.name });
    await page.mouse.move(2, 2);
    await expect(treeRow).toHaveAttribute('data-hue', 'sky');
    await expect(treeRow.locator('[data-testid="tree-rail"]')).toHaveCount(0);
    const treePaint = await paintOf(treeRow);
    expect([sky.rest, sky.hover]).toContain(treePaint);

    await modeTab(page, 'automations').click();
    const row = page.locator('[data-testid="script-a"]');
    await expect(row.locator('[data-testid="script-rail"]')).toHaveCount(0);
    expect([sky.rest, sky.hover]).toContain(await paintOf(row));

    // No colour: no band, neutral row.
    const plain = page.locator('[data-testid="script-b"]');
    await expect(plain).toHaveAttribute('data-hue', '');
    await expect(plain.locator('.codicon-play')).toBeVisible();
  });
});
