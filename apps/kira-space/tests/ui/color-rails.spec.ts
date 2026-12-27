import type { ConnectionSummary } from '@shared/domain/connection';
import { customScript } from '@workbench/testing/ui/scenarios/scriptFixtures';
import { codicon, expect, part, studioTest, style, test, type UiLocator } from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { connectionSummary } from './studio/support/engineFixture';
import { adeV2Control, gotoAdeRepos, hueBand, openAdeRepos } from './support/adeV2';
import { repoOpenOk } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import { restoredRepoTabs } from './support/repoFiles';

// One colour band across modules. File name kept for history.

const REPO = {
  id: 'repo-rail-1',
  name: 'rail-repo',
  root: '/tmp/rail-repo',
  repoId: '/tmp/rail-repo',
  sortOrder: 1,
  color: 'cyan',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

// The test answers these itself.
const OWN: readonly string[] = [
  IPC.windowsEnsure,
  IPC.codeWorkspaceListRepos,
  IPC.customScriptsList,
];

const SCRIPT = {
  ...customScript('script-rail', '', 0),
  name: 'Rail script',
  command: 'npm run dev',
  workingDir: '',
  color: 'cyan',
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

const GIT = {
  repoId: REPO.repoId,
  extraResults: { 'repo.open': repoOpenOk(REPO), 'worktree.list': WORKTREE_LIST_RESULT },
};

const paintOf = (el: UiLocator) => style(el, 'background-color');

test('repo, worktree, script and nav rows and the repo tab share one band ground', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    gitStream: GIT,
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'a.ts' }]),
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
      // What the Repositories page reads on the way.
      ...adeV2Control().filter((e) => !OWN.includes(e.channel)),
    ],
  });
  const sky = hueBand('sky');

  const repoRow = page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`);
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
  // Rest band when idle, hover band when active or hovered; legacy `cyan` paints `sky`.
  expect([sky.rest, sky.hover]).toContain(await paintOf(tab));
});

test('a colour swatch paints the band its owner wears', async ({ relaunch }) => {
  const { window: page } = await openAdeRepos(relaunch, [
    {
      channel: IPC.codeWorkspaceSetRepoColor,
      response: {
        id: 'repo-web-app',
        name: 'acme-customer-dashboard-web-frontend',
        root: '/tmp/acme-customer-dashboard-web-frontend',
        repoId: '/tmp/acme-customer-dashboard-web-frontend',
        sortOrder: 1,
        color: 'sky',
        createdAt: '2026-01-01T00:00:00.000Z',
        hidden: false,
      },
    },
  ]);
  const group = page.locator('[data-testid="repo-color"]');
  const red = group.locator('[data-testid="color-red"]');
  const sky = group.locator('[data-testid="color-sky"]');
  const border = (el: UiLocator) => style(el, 'border-top-color');
  await expect(red).toBeVisible();
  expect(await paintOf(red)).toBe(hueBand('red').rest);
  expect(await border(red)).not.toBe('rgba(0, 0, 0, 0)');

  await sky.click();
  const navRow = page.locator('[data-testid="ade-repos-repo"][data-repo-id="repo-web-app"]');
  await expect(navRow).toHaveAttribute('data-hue', 'sky');
  await page.mouse.move(2, 2);
  // Checked swatch keeps its band and border; the owner's row wears the same hue.
  await expect(sky).toBeChecked();
  expect(await paintOf(sky)).toBe(hueBand('sky').rest);
  expect(await border(sky)).not.toBe('rgba(0, 0, 0, 0)');
  // The selected row wears the hover band, an idle one the rest band the swatch paints.
  expect([hueBand('sky').rest, hueBand('sky').hover]).toContain(await paintOf(navRow));

  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();
  await page.locator('[data-testid="repo-row"]').first().click({ button: 'right' });
  await page.locator('[data-testid="menu-item-color"]').click();
  const swatchOf = (id: string) =>
    page.locator(`[data-testid="menu-item-${id}"] [data-testid="menu-swatch"]`);
  await expect(swatchOf('color-red')).toBeVisible();
  expect(await paintOf(swatchOf('color-red'))).toBe(hueBand('red').rest);
  await expect(
    page.locator(
      `[data-testid="menu-item-color-none"] [data-testid="menu-swatch"]${part('swatch-none')}`,
    ),
  ).toHaveCount(1);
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
    gitStream: GIT,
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

  const CONNECTION: ConnectionSummary = connectionSummary(
    'postgres',
    5432,
    'testdb',
    'testuser',
    'conn-rail',
    'Rail Conn',
    'cyan',
  );

  function script(id: string, color: string, sortOrder: number) {
    return {
      id,
      name: `Script ${id}`,
      command: 'npm run dev',
      workingDir: '/tmp/demo-repo',
      dirMode: 'fixed',
      useAdeDir: false,
      kind: 'script',
      params: [],
      smart: null,
      schedule: null,
      mcp: null,
      savedSecrets: [],
      environment: '',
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

    const plain = page.locator('[data-testid="script-b"]');
    await expect(plain).toHaveAttribute('data-hue', '');
    await expect(plain.locator(`${codicon('play')}`)).toBeVisible();
  });
});
