import { expect, test, type UiPage } from './fixtures';
import { openedRepo } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// The Git panel's Repos/Review choice persists in `kira.git.panelTab`, defaults to Repos, never
// resets on mount.

const REPO = {
  id: 'repo-tab-1',
  name: 'tab-repo',
  root: '/tmp/tab-repo',
  repoId: '/tmp/tab-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
  { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
];

const panelTab = (page: UiPage, name: 'repos' | 'files' | 'review') =>
  page.locator(`[data-testid="git-panel-tab-${name}"]`);
const modeTab = (page: UiPage, mode: 'git' | 'automations') =>
  page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);

test('opening a repo from the Repos list leaves the Repos tab selected', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, gitStream: openedRepo(REPO) });
  await expect(panelTab(page, 'repos')).toHaveAttribute('aria-pressed', 'true');
  await page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`).click();
  await expect(page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]')).toHaveCount(
    1,
  );
  await expect(panelTab(page, 'repos')).toHaveAttribute('aria-pressed', 'true');
  await expect(panelTab(page, 'review')).toHaveAttribute('aria-pressed', 'false');
});

// The file view moved into agent tasks, so a stored 'files' choice falls back to Repos.
test('a stored Files choice falls back to Repos; the panel has no Files tab', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: CONTROL,
    storage: { 'kira.git.panelTab': 'files' },
  });
  await expect(panelTab(page, 'repos')).toHaveAttribute('aria-pressed', 'true');
  await expect(panelTab(page, 'files')).toHaveCount(0);
});

test('the picked tab survives leaving the Git module and coming back', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, gitStream: openedRepo(REPO) });
  await page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`).click();
  await panelTab(page, 'review').click();
  await expect(panelTab(page, 'review')).toHaveAttribute('aria-pressed', 'true');

  await modeTab(page, 'automations').click();
  await expect(panelTab(page, 'review')).toHaveCount(0);
  await modeTab(page, 'git').click();
  await expect(panelTab(page, 'review')).toHaveAttribute('aria-pressed', 'true');
});

test('the picked tab survives a reload with a restored repo workspace', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      ...CONTROL,
      {
        channel: IPC.tabsList,
        response: [
          {
            id: 'restored-repo-graph',
            kind: 'repo-graph',
            connectionId: null,
            path: '',
            order: 0,
            active: true,
            workspaceId: REPO.id,
            state: { viewState: null, reviewSession: null },
          },
        ],
      },
    ],
    gitStream: openedRepo(REPO),
  });
  await expect(panelTab(page, 'repos')).toHaveAttribute('aria-pressed', 'true');
  await panelTab(page, 'review').click();
  await expect(panelTab(page, 'review')).toHaveAttribute('aria-pressed', 'true');

  await page.reload();
  await expect(panelTab(page, 'review')).toHaveAttribute('aria-pressed', 'true');
});
