import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { scroll } from '@workbench/testing/ui/driver/web';
import { defaultSettings } from '../support/appConstants';
import { test } from './fixtures';
import { freezeClock, runCoalesceWindow } from './support/clock';
import { gitStreamEmit, gitStreamRequests } from './support/gitStreamMock';
import {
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

// The pinned graph tab stays mounted while hidden: returning must not re-walk the graph or lose
// scroll or selection.

const grid = '[data-testid="commit-grid"]';
const row = (p: UiPage, n: number) => p.locator(`${grid} ${part('grid-row')}[data-row="${n}"]`);
const viewport = (p: UiPage) =>
  p.locator(`${grid} ${part('grid-viewport-top')}.slick-viewport-left`);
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
    .poll(() => viewport(page).evaluate((el) => el.scrollHeight > el.clientHeight * 4), {
      timeout: 15_000,
    })
    .toBe(true);
  return page;
}

async function openFileTab(page: UiPage): Promise<void> {
  await repoTab(page, 'repo-file').click();
  await expect(page.locator('[data-testid="repo-file-editor"]')).toBeVisible();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeHidden();
}

const tag = (p: UiPage) =>
  p.locator(grid).evaluate((el) => {
    (el as HTMLElement).dataset.p342 = 'kept';
  });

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
  await tag(page);
  const before = {
    init: await count(page, 'app.init'),
    stream: await count(page, 'graph.stream'),
    refresh: await count(page, 'graph.refresh'),
  };

  await openFileTab(page);
  await repoTab(page, 'repo-graph').click();

  await expect(page.locator(grid)).toHaveAttribute('data-p342', 'kept');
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

test('switching to the ADE module and back keeps the graph mounted', async ({ relaunch }) => {
  const page = await boot(relaunch);
  await tag(page);
  const before = { init: await count(page, 'app.init'), stream: await count(page, 'graph.stream') };

  await page.locator('[data-testid="mode-tab"][data-mode="ade"]').click();
  await expect(page.locator('[data-testid="repo-graph-host"]')).toBeHidden();
  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();

  await expect(row(page, 0)).toBeVisible();
  await expect(page.locator(grid)).toHaveAttribute('data-p342', 'kept');
  expect(await count(page, 'app.init')).toBe(before.init);
  expect(await count(page, 'graph.stream')).toBe(before.stream);
});

test('a date-format change applies to the already-mounted graph', async ({ relaunch }) => {
  const page = await boot(relaunch, {}, [
    ...CONTROL,
    {
      channel: IPC.settingsSet,
      response: {
        ...defaultSettings,
        appearance: { ...defaultSettings.appearance, dateFormat: 'absolute' },
      },
    },
  ]);
  await tag(page);
  const detail = page.locator('[data-testid="detail-region"]');
  await page.keyboard.press('Escape');
  await expect(detail).toHaveCount(0);
  const date = row(page, 0).locator(part('grid-cell-date')).first();
  const relative = await date.innerText();

  await page.locator('[data-testid="open-settings"]').click();
  await page.locator('[data-testid="settings-date-format-absolute"]').click();
  await page.locator('[data-testid="settings-save"]').click();

  await expect(date).not.toHaveText(relative);
  await expect(page.locator(grid)).toHaveAttribute('data-p342', 'kept');
});

test('a refresh while the graph is hidden defers to one in-place refresh on show', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  await tag(page);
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
  await expect(page.locator(grid)).toHaveAttribute('data-p342', 'kept');
  await expect(row(page, 0)).toBeVisible();
  expect(await count(page, 'app.init')).toBe(init);
  expect(await count(page, 'graph.stream')).toBe(stream);
});

test('closing the workspace unmounts the kept graph; reopening mounts cold', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  const errors = trackErrors(page);
  await tag(page);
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
  await expect(page.locator(grid)).not.toHaveAttribute('data-p342', 'kept');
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
  await detail.evaluate((el) => {
    (el as HTMLElement).dataset.p343 = 'kept';
  });

  await openFileTab(page);
  await page.locator('[data-testid="repo-file-editor"]').click();
  await repoTab(page, 'repo-graph').click();

  await expect(detail).toBeVisible();
  await expect(detail).toHaveAttribute('data-p343', 'kept');
  expect(errors).toEqual([]);
});
