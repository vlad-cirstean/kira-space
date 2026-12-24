import { buildPackedChunk } from '@kira/git-core/testing/packedChunk';
import { expect } from '@playwright/test';
import { test } from '../ui/fixtures';
import { buildGraphStreamChunk } from '../ui/support/graphStreamFixture';
import { IPC } from '../ui/support/ipcChannels';
import type { ControlSnapshot } from '../ui/support/types';
import { graphMockResults, graphParents, graphTab, graphViewState } from './support/gitGraph';

// Mocked git transport; commit times sit a fixed 3.5h before the run, so the date column reads
// "3h".

const REPO = {
  id: 'repo-visual-1',
  name: 'visual-repo',
  root: '/tmp/visual-repo',
  repoId: '/tmp/visual-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
};

const sha = (n: number) => (n + 1).toString(16).padStart(2, '0').repeat(20);
const NOW_SECONDS = Math.floor(Date.now() / 1000) - 3.5 * 3600;
const IDENTITY = {
  name: 'Fake Author',
  email: 'fake@example.com',
  timestamp: Math.floor(NOW_SECONDS),
};

const SUBJECTS = [
  "Merge branch 'feature/search' into main",
  'Add search box to the toolbar',
  'Fix off-by-one in paging',
  'Refactor the commit store',
  'Add column resize handles',
  'Document the keyboard shortcuts',
  'Release 1.0.0',
  'Tighten the lane palette',
  'Add the detail pane',
  'Initial commit',
];

const rows = SUBJECTS.map((subject, n) => ({
  sha: sha(n),
  subject,
  parents: graphParents(sha, n),
  decoration:
    n === 0
      ? [
          { kind: 'branch' as const, name: 'main', isHead: true },
          { kind: 'remoteBranch' as const, name: 'origin/main' },
        ]
      : n === 1
        ? [{ kind: 'branch' as const, name: 'feature/search', isHead: false }]
        : n === 4
          ? [
              {
                kind: 'branch' as const,
                name: 'feature/column-widths-persist-per-tab',
                isHead: false,
              },
              {
                kind: 'remoteBranch' as const,
                name: 'origin/feature/column-widths-persist-per-tab',
              },
              {
                kind: 'branch' as const,
                name: 'release/2026-10-candidate-with-long-name',
                isHead: false,
              },
              { kind: 'tag' as const, name: 'v2.0.0-rc.1' },
              { kind: 'remoteBranch' as const, name: 'origin/release/2026-10-candidate' },
            ]
          : n === 6
            ? [{ kind: 'tag' as const, name: 'v1.0.0' }]
            : [],
}));

const MOCK_RESULTS = graphMockResults({
  repo: REPO,
  identity: IDENTITY,
  subjects: SUBJECTS,
  rows,
  sha,
  tag: 'v1.0.0',
  body: 'Adds a search box to the toolbar with case, word and regex toggles.\n\nThe row list filters as you type.',
  trailers: [{ token: 'Co-authored-by', value: 'Fake Author <fake@example.com>' }],
});

const CONTROL: ControlSnapshot[] = [{ channel: IPC.codeWorkspaceListRepos, response: [REPO] }];

const VIEW_STATE = graphViewState(
  REPO.repoId,
  rows.length,
  { author: 140, date: 152, graph: 60 },
  380,
);

async function openGraph(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const { window: win } = await relaunch({
    control: [
      ...CONTROL,
      {
        channel: IPC.tabsList,
        response: [graphTab('visual-repo-graph', REPO.id, VIEW_STATE)],
      },
    ],
    gitStream: {
      repoId: REPO.repoId,
      extraResults: MOCK_RESULTS,
      graphStreamChunks: [
        buildGraphStreamChunk(
          REPO.repoId,
          0,
          buildPackedChunk(rows, { timestamp: IDENTITY.timestamp }),
        ),
      ],
    },
  });
  await win.setViewportSize({ width: 1400, height: 820 });
  await expect(win.locator('[data-testid="commit-grid"] .slick-row[data-row="9"]')).toBeVisible();
  await expect(win.locator('[data-testid="uncommitted-strip"]')).toBeVisible();
  return win;
}

test('git module: graph (P229)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await expect(win.locator('[data-testid="repo-graph-host"]')).toHaveScreenshot('git-graph.png');
});

test('git module: graph with the detail pane (P229)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await win.locator('[data-testid="commit-grid"] .slick-row[data-row="1"]').click();
  await expect(win.locator('[data-testid="detail-region"]')).toBeVisible();
  await expect(
    win.locator('[data-testid="detail-region"] [data-testid="file-tree-row"]').first(),
  ).toBeVisible();
  await expect(win.locator('[data-testid="repo-graph-host"]')).toHaveScreenshot(
    'git-graph-detail.png',
  );
});

test('git module: stash dialog (P229)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await win.locator('[data-testid="stash-changes-button"]').click();
  const dialog = win.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveScreenshot('git-stash-dialog.png');
});

test('git module: repository settings dialog (P256)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await win.locator('[data-testid="repo-settings-button"]').click();
  const dialog = win.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveScreenshot('git-repo-settings-dialog.png');
});

test('git module: branch picker (P256)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await win.locator('[data-testid="branch-trigger"]').click();
  const picker = win.getByRole('dialog');
  await expect(picker).toBeVisible();
  await expect(picker).toHaveScreenshot('git-refs-popover.png');
});

test('git module: row context menu (P258)', async ({ relaunch }) => {
  const win = await openGraph(relaunch);
  await win
    .locator('[data-testid="commit-grid"] .slick-row[data-row="1"]')
    .click({ button: 'right' });
  const menu = win.getByRole('menu');
  await expect(menu).toBeVisible();
  await expect(menu).toHaveScreenshot('git-row-menu.png');
});
