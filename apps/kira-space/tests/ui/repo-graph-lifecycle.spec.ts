import { expect, test } from './fixtures';
import { freezeClock, runCoalesceWindow } from './support/clock';
import {
  gitStreamEmit,
  gitStreamParams,
  gitStreamRequests,
  installGitStreamMock,
} from './support/gitStreamMock';
import {
  manyRowShas,
  manyRows,
  openPortGraph,
  openPortGraphWithFile,
  PORT_CONTROL,
  PORT_REPO,
  refsAtTip,
  singleRowChunks,
} from './support/gitUiPortFixtures';
import { IPC } from './support/ipcChannels';
import { repoRowById, repoTab } from './support/repoRows';
import type { ControlSnapshot } from './support/types';

const REPO = {
  id: 'repo-lifecycle-1',
  name: 'lifecycle-repo',
  root: '/tmp/lifecycle-repo',
  repoId: '/tmp/lifecycle-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
  {
    channel: IPC.codeWorkspaceReadFile,
    args: { id: REPO.id, path: 'a.ts' },
    response: {
      kind: 'found',
      text: 'export const a = 1;\n',
      bytes: 21,
      limitBytes: 8 * 1024 * 1024,
      language: 'typescript',
    },
  },
];

const PORT_FILE_CONTROL: ControlSnapshot[] = [
  ...PORT_CONTROL,
  {
    channel: IPC.codeWorkspaceReadFile,
    args: { id: PORT_REPO.id, path: 'a.ts' },
    response: {
      kind: 'found',
      text: 'export const a = 1;\n',
      bytes: 21,
      limitBytes: 8 * 1024 * 1024,
      language: 'typescript',
    },
  },
];

// `tab-strip-pinned` is a sibling of `tab-strip-row`; `tab-strip-wrapper` is their common ancestor.

// Scoped to its own host: Review stays mounted via v-show, so both can carry a `connection-state`
// span.
function connectionStateIn(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  hostTestId: string,
) {
  return page.locator(`[data-testid="${hostTestId}"] [data-testid="connection-state"]`);
}

// A cold mount reached the graph only after a manual Retry: app.init was sent before the socket's
// open ack.
test('bug 2 regression: a cold repo open reaches the graph with no boot-retry click', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await installGitStreamMock(page, REPO.repoId);

  await repoRowById(page, REPO.id).click();

  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();
  await expect(connectionStateIn(page, 'repo-graph-host')).toHaveText('connected');
  await expect(page.locator('[data-testid="boot-error"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="boot-retry"]')).toHaveCount(0);
});

test("bug 1 regression: disposing another mount's lease leaves the graph live", async ({
  relaunch,
}) => {
  const page = await openPortGraphWithFile(relaunch, {
    file: 'a.ts',
    fileActive: false,
    chunks: singleRowChunks(manyRows(3)),
    results: { 'refs.list': refsAtTip(manyRowShas(0)) },
    control: PORT_FILE_CONTROL,
  });
  await expect(connectionStateIn(page, 'repo-graph-host')).toHaveText('connected');

  await repoTab(page, 'repo-file').click();
  await expect(page.locator('[data-testid="repo-file-editor"]')).toBeVisible();
  await repoTab(page, 'repo-file').hover();
  await repoTab(page, 'repo-file').locator('[data-testid="tab-close"]').click();
  await expect(page.locator('[data-testid="repo-file-editor"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();

  const before = (await gitStreamRequests(page)).filter((m) => m === 'graph.refresh').length;
  await freezeClock(page);
  await gitStreamEmit(page, 'repo.changed', { repoId: PORT_REPO.repoId, kind: 'refsChanged' });
  await runCoalesceWindow(page);
  await expect
    .poll(async () => (await gitStreamRequests(page)).filter((m) => m === 'graph.refresh').length)
    .toBe(before + 1);
  await expect(connectionStateIn(page, 'repo-graph-host')).toHaveText('connected');
  await expect(page.locator('[data-testid="boot-error"]')).toHaveCount(0);
});

test('a folder that is no repository is offered to open again', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: [],
    results: { 'repo.open': { kind: 'notARepository', path: PORT_REPO.root } },
  });
  const panel = page.locator('[data-testid="no-repository-panel"]');
  await expect(panel).toContainText('Open a repository');
  const opens = async () => (await gitStreamRequests(page)).filter((m) => m === 'repo.open').length;
  await expect.poll(opens).toBeGreaterThan(0);
  const before = await opens();

  await page.locator(`[data-testid="no-repository-option-${PORT_REPO.root}"]`).click();
  await expect.poll(opens).toBe(before + 1);
  await expect(panel).toBeVisible();
});

test('a folder that fails to open says why on the panel', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: [],
    results: {
      'repo.open': {
        __sequence: [
          { kind: 'notARepository', path: PORT_REPO.root },
          { __error: { code: 'E_GIT', message: 'the disk is gone' } },
        ],
      },
    },
  });
  const panel = page.locator('[data-testid="no-repository-panel"]');
  await expect(panel).toContainText('Open a repository');
  await page.locator(`[data-testid="no-repository-option-${PORT_REPO.root}"]`).click();
  await expect(panel.locator('[data-testid="no-repository-pick-error"]')).toContainText(
    'the disk is gone',
  );
});

test('the graph tells the backend whether it is looked at', async ({ relaunch }) => {
  const page = await openPortGraphWithFile(relaunch, {
    file: 'a.ts',
    fileActive: false,
    chunks: singleRowChunks(manyRows(3)),
    results: { 'refs.list': refsAtTip(manyRowShas(0)), 'branch.syncChangeRequests': {} },
    control: PORT_FILE_CONTROL,
  });
  await expect(page.locator('[data-testid="commit-grid"]')).toBeVisible();
  const focused = async () =>
    ((await gitStreamParams(page, 'branch.syncChangeRequests')) as { focused?: boolean }[]).map(
      (call) => call.focused,
    );

  await repoTab(page, 'repo-file').click();
  await expect.poll(async () => (await focused()).at(-1)).toBe(false);

  await repoTab(page, 'repo-graph').click();
  await expect.poll(async () => (await focused()).at(-1)).toBe(true);

  // Another module hides the graph while its tab stays the repository's active one.
  await page.locator('[data-testid="mode-tab"][data-mode="studio"]').click();
  await expect.poll(async () => (await focused()).at(-1)).toBe(false);

  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();
  await expect.poll(async () => (await focused()).at(-1)).toBe(true);
});
