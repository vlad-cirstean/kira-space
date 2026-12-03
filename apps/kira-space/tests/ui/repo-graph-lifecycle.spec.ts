import { expect, test } from './fixtures';
import { freezeClock, runCoalesceWindow } from './support/clock';
import { gitStreamEmit, gitStreamRequests, installGitStreamMock } from './support/gitStreamMock';
import {
  manyRowShas,
  manyRows,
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

// `tab-strip-pinned` is a sibling of `tab-strip-row`; `tab-strip-wrapper` is their common ancestor.

// Scoped to its own host: Review stays mounted via v-show, so a graph tab and an activated Review segment can both carry a `connection-state` span.
function connectionStateIn(page: import('@playwright/test').Page, hostTestId: string) {
  return page.locator(`[data-testid="${hostTestId}"] [data-testid="connection-state"]`);
}

// A cold mount reached the graph only after a manual Retry: the git stream channel sent app.init before the socket's open ack. Deterministic, not flaky.
test('bug 2 regression: a cold repo open reaches the graph with no boot-retry click', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  // Install before the workspace opens: gitTransportFor is lazy, first triggered by RepoGraphView.vue's mount.
  await installGitStreamMock(page, REPO.repoId);

  await repoRowById(page, REPO.id).click();

  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();
  await expect(connectionStateIn(page, 'repo-graph-host')).toHaveText('connected');
  await expect(page.locator('[data-testid="boot-error"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="boot-retry"]')).toHaveCount(0);
});

// The dispose must release only its own registrations; closing the shared socket would stop graph auto-refresh.
test("bug 1 regression: disposing another mount's lease leaves the graph live", async ({
  relaunch,
}) => {
  const page = await openPortGraphWithFile(relaunch, {
    file: 'a.ts',
    fileActive: false,
    chunks: singleRowChunks(manyRows(3)),
    results: { 'refs.list': refsAtTip(manyRowShas(0)) },
    control: [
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
    ],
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
