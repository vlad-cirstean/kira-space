import { defaultSettings } from '../support/appConstants';
import { expect, part, scroll, test, type UiPage } from './fixtures';
import { adeFixture } from './support/adeV2';
import { freezeClock, runCoalesceWindow } from './support/clock';
import { contract } from './support/contract';
import { gitStreamEmit, gitStreamRequests } from './support/gitStreamMock';
import {
  COMMIT_DETAIL,
  manyRowShas,
  manyRows,
  openPortGraphWithFile,
  PORT_REPO,
  type Relaunch,
  refsAtTip,
  singleRowChunks,
} from './support/gitUiPortFixtures';
import { IPC } from './support/ipcChannels';
import { trackErrors } from './support/pageErrors';
import { repoTab } from './support/repoRows';
import type { ControlSnapshot } from './support/types';
import { keptNodes } from './support/upperPort';

// The pinned graph tab stays mounted while hidden: returning must not re-walk the graph or lose
// scroll or selection.

const grid = '[data-testid="commit-grid"]';
const row = (p: UiPage, n: number) => p.locator(`${grid} ${part('grid-row')}[data-row="${n}"]`);
const viewport = (p: UiPage) => p.locator(`${grid} ${part('grid-viewport-top')}`).first();
const count = async (p: UiPage, method: string) =>
  (await gitStreamRequests(p)).filter((m) => m === method).length;

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.codeWorkspaceListRepos, response: [PORT_REPO] },
  {
    channel: IPC.codeWorkspaceReadFile,
    args: { id: PORT_REPO.id, path: 'a.ts' },
    response: {
      kind: 'found',
      text: 'export const a = 1;\nexport const b = 2;\n',
      bytes: 40,
      limitBytes: 8 * 1024 * 1024,
      language: 'typescript',
    },
  },
];

async function boot(
  relaunch: Relaunch,
  extra: Record<string, unknown> = {},
  control: ControlSnapshot[] = CONTROL,
): Promise<UiPage> {
  const page = await openPortGraphWithFile(relaunch, {
    chunks: singleRowChunks(manyRows(300)),
    results: { 'refs.list': refsAtTip(manyRowShas(0)), ...extra },
    control,
    file: 'a.ts',
    fileActive: false,
  });
  await expect(row(page, 0)).toBeVisible({ timeout: 15_000 });
  await expect
    .poll(
      () =>
        scroll(viewport(page))
          .read()
          .then((s) => s.height > s.clientHeight * 4),
      {
        timeout: 15_000,
      },
    )
    .toBe(true);
  return page;
}

async function openFileTab(page: UiPage): Promise<void> {
  await repoTab(page, 'repo-file').click();
  await expect(page.locator('[data-testid="repo-file-editor"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeHidden();
}

const ABSOLUTE_DATES: ControlSnapshot = {
  channel: IPC.settingsSet,
  response: {
    ...defaultSettings,
    appearance: { ...defaultSettings.appearance, dateFormat: 'absolute' },
  },
};

test('opening a file and returning keeps the graph mounted with scroll and selection', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  const errors = trackErrors(page);
  await scroll(viewport(page)).to({ top: 2000 });
  await expect
    .poll(() =>
      scroll(viewport(page))
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(1500);
  const saved = await scroll(viewport(page))
    .read()
    .then((s) => s.top);
  const selected = page.locator(`${grid} ${part('grid-row')}[aria-selected="true"]`);
  const visibleRow = page.locator(`${grid} ${part('grid-row')}`).nth(3);
  await visibleRow.click();
  await expect(selected.first()).toBeVisible();
  const before = {
    init: await count(page, 'app.init'),
    stream: await count(page, 'graph.stream'),
    refresh: await count(page, 'graph.refresh'),
  };

  await openFileTab(page);
  await repoTab(page, 'repo-graph').click();

  expect(await count(page, 'app.init')).toBe(before.init);
  expect(await count(page, 'graph.stream')).toBe(before.stream);
  expect(await count(page, 'graph.refresh')).toBe(before.refresh);
  await expect
    .poll(
      async () =>
        Math.abs(
          (await scroll(viewport(page))
            .read()
            .then((s) => s.top)) - saved,
        ),
      {
        timeout: 5000,
      },
    )
    .toBeLessThanOrEqual(28);
  await expect(selected.first()).toBeVisible();
  await expect(page.locator('[data-testid="boot-error"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('"Open in graph" from a file scrolls the hidden graph to the commit once shown', async ({
  relaunch,
}) => {
  const page = await boot(relaunch, {
    'blame.line': {
      sha: manyRowShas(250),
      author: 'Fake Author',
      summary: 'Row 250',
      authorTimeSeconds: 1_700_000_000,
    },
  });
  await repoTab(page, 'repo-file').click();
  const editor = page.locator('[data-testid="repo-file-editor"]');
  await expect(editor).toBeVisible();
  await editor.locator(part('editor-lines')).click();
  await page.keyboard.press('ArrowDown');
  // The reveal action is a no-op until the cursor line's blame has resolved. The keyboard opens
  // the menu: a right-click moves the cursor and restarts the blame lookup.
  await expect(editor.locator(part('editor-blame'))).toContainText('Fake Author');
  await page.keyboard.press('Shift+F10');
  const reveal = page.getByText('Open blame commit in graph');
  // Hover first: a click straight after the menu opens is dropped under load.
  await reveal.hover();
  await reveal.click();

  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeVisible();
  await expect(
    page.locator(`${grid} ${part('grid-row')}[aria-selected="true"]`).first(),
  ).toBeInViewport();
  await expect
    .poll(() =>
      scroll(viewport(page))
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(5000);
});

// Opening the ADE module reads its board; empty answers are enough here.
const ADE: ControlSnapshot[] = [
  { channel: IPC.adeTaskBoard, response: adeFixture('board') },
  { channel: IPC.adeTaskHistory, response: adeFixture('history') },
  { channel: IPC.adeTaskChangeRequests, response: adeFixture('change-requests') },
  { channel: IPC.adeTaskArtifacts, response: { artifacts: [], gaps: [] } },
  { channel: IPC.adeTaskTimeline, response: contract('ade-timeline', 'TaskTimeline') },
  {
    channel: IPC.adeTaskPanelForward,
    response: { items: [], targets: [], unreachable: 0, dropped: 0, preview: '' },
  },
  { channel: IPC.adeTaskFilesLaunchers, response: contract('ade-task-files', 'launchers') },
];

test('switching to the ADE module and back keeps the graph mounted', async ({ relaunch }) => {
  const page = await boot(relaunch, {}, [...CONTROL, ...ADE]);
  const before = { init: await count(page, 'app.init'), stream: await count(page, 'graph.stream') };

  await page.locator('[data-testid="mode-tab"][data-mode="ade"]').click();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeHidden();
  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();

  await expect(row(page, 0)).toBeVisible();
  expect(await count(page, 'app.init')).toBe(before.init);
  expect(await count(page, 'graph.stream')).toBe(before.stream);
});

test('a date-format change applies to the already-mounted graph', async ({ relaunch }) => {
  const page = await boot(relaunch, {}, [...CONTROL, ABSOLUTE_DATES]);
  const before = { init: await count(page, 'app.init'), stream: await count(page, 'graph.stream') };
  const detail = page.locator('[data-testid="detail-region"]');
  await page.keyboard.press('Escape');
  await expect(detail).toHaveCount(0);
  const date = row(page, 0).locator(part('grid-cell-date')).first();
  const relative = await date.innerText();

  await page.locator('[data-testid="open-settings"]').click();
  await page.locator('[data-testid="settings-date-format-absolute"]').click();
  await page.locator('[data-testid="settings-save"]').click();

  await expect(date).not.toHaveText(relative);
  expect(await count(page, 'app.init')).toBe(before.init);
  expect(await count(page, 'graph.stream')).toBe(before.stream);
});

test('a refresh while the graph is hidden defers to one in-place refresh on show', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  await openFileTab(page);
  const init = await count(page, 'app.init');
  const stream = await count(page, 'graph.stream');
  const refresh = await count(page, 'graph.refresh');

  await freezeClock(page);
  await gitStreamEmit(page, 'repo.changed', { repoId: PORT_REPO.repoId, kind: 'refsChanged' });
  await gitStreamEmit(page, 'repo.changed', { repoId: PORT_REPO.repoId, kind: 'refsChanged' });
  await runCoalesceWindow(page);
  expect(await count(page, 'graph.refresh')).toBe(refresh);

  await repoTab(page, 'repo-graph').click();
  await runCoalesceWindow(page);
  await expect.poll(() => count(page, 'graph.refresh'), { timeout: 2000 }).toBe(refresh + 1);
  await expect(row(page, 0)).toBeVisible();
  expect(await count(page, 'app.init')).toBe(init);
  expect(await count(page, 'graph.stream')).toBe(stream);
});

test('closing the workspace unmounts the kept graph; reopening mounts cold', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  const errors = trackErrors(page);
  await openFileTab(page);

  await page.locator('[data-testid="git-panel-tab-repos"]').click();
  await page
    .locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`)
    .click({ button: 'right' });
  await page.locator('[data-testid="menu-item-close"]').click();
  await expect(page.locator('[data-testid="git-start"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toHaveCount(0);

  await page.locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`).click();
  await expect(
    page.locator('[data-testid="repo-graph-host"] [data-testid="connection-state"]'),
  ).toHaveText('connected');
  expect(errors).toEqual([]);
});

test('opening a file and returning keeps the commit detail pane open', async ({ relaunch }) => {
  const page = await boot(relaunch);
  const errors = trackErrors(page);
  const detail = page.locator('[data-testid="detail-region"]');
  await page
    .locator(`${grid} ${part('grid-row')}`)
    .nth(3)
    .click();
  await expect(detail).toBeVisible();
  const before = { init: await count(page, 'app.init'), stream: await count(page, 'graph.stream') };

  await openFileTab(page);
  await page.locator('[data-testid="repo-file-editor"]').click();
  await repoTab(page, 'repo-graph').click();

  await expect(detail).toBeVisible();
  expect(await count(page, 'app.init')).toBe(before.init);
  expect(await count(page, 'graph.stream')).toBe(before.stream);
  expect(errors).toEqual([]);
});

test('the kept graph and detail pane stay the same DOM nodes until the workspace closes', async ({
  relaunch,
}) => {
  const page = await boot(relaunch, { 'commit.detail': COMMIT_DETAIL }, [
    ...CONTROL,
    ...ADE,
    ABSOLUTE_DATES,
  ]);
  const detail = page.locator('[data-testid="detail-region"]');
  const toggle = page.locator('[data-testid="meta-body-toggle"]');
  const selected = page.locator(`${grid} ${part('grid-row')}[aria-selected="true"]`);
  const top = () =>
    scroll(viewport(page))
      .read()
      .then((s) => s.top);
  await row(page, 3).click();
  await expect(detail).toBeVisible();
  await toggle.click();
  await scroll(viewport(page)).to({ top: 40 });
  await expect.poll(top).toBe(40);
  const sameGrid = await keptNodes(page.locator(grid));
  const sameDetail = await keptNodes(detail);
  const kept = async () => {
    await expect(toggle).toHaveText('Show less');
    await expect(selected).toHaveAttribute('data-row', '3');
    await expect.poll(top).toBe(40);
    await sameGrid();
  };

  await openFileTab(page);
  await page.locator('[data-testid="repo-file-editor"]').click();
  await repoTab(page, 'repo-graph').click();
  await kept();
  await sameDetail();

  await page.locator('[data-testid="mode-tab"][data-mode="ade"]').click();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeHidden();
  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();
  await expect(row(page, 3)).toBeVisible();
  await kept();

  await page.locator('[data-testid="open-settings"]').click();
  await page.locator('[data-testid="settings-date-format-absolute"]').click();
  await page.locator('[data-testid="settings-save"]').click();
  await kept();

  await openFileTab(page);
  await gitStreamEmit(page, 'repo.changed', { repoId: PORT_REPO.repoId, kind: 'refsChanged' });
  await repoTab(page, 'repo-graph').click();
  await sameGrid();
  await expect(detail).toBeVisible();

  await openFileTab(page);
  await page.locator('[data-testid="git-panel-tab-repos"]').click();
  await page
    .locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`)
    .click({ button: 'right' });
  await page.locator('[data-testid="menu-item-close"]').click();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toHaveCount(0);
  await page.locator(`[data-testid="repo-row"][data-repo-id="${PORT_REPO.id}"]`).click();
  await expect(page.locator(grid)).toBeVisible();
  await expect(selected).toHaveCount(0);
  await expect(toggle).toHaveCount(0);
  await expect.poll(top).toBe(0);
});

test('a hover over the inline blame names the author and the date', async ({ relaunch }) => {
  const page = await boot(relaunch, {
    'blame.line': {
      sha: manyRowShas(250),
      author: 'Fake Author',
      summary: 'Row 250',
      authorTimeSeconds: 1_700_000_000,
    },
  });
  await repoTab(page, 'repo-file').click();
  const editor = page.locator('[data-testid="repo-file-editor"]');
  await editor.locator(part('editor-lines')).click();
  await expect(editor.locator(part('editor-blame'))).toContainText('Fake Author');
  await editor.locator(part('editor-blame-hit')).hover();
  await expect(page.locator(part('editor-blame-card'))).toContainText(
    'Fake Author, 2023-11-14 22:13',
  );
});
