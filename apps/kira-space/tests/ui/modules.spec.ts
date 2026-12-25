import { expect, test, type UiPage } from './fixtures';
import { adeV2Control } from './support/adeV2';
import { repoOpenOk } from './support/gitStreamMock';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Module switching is cross-store state: mode, workspace and per-workspace tab filtering shift
// together.

function modeTab(page: UiPage, mode: 'git' | 'automations' | 'ade') {
  return page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);
}

test('the title bar lists Agents, Runs, the Studio modules, then Git last', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch();
  const switcher = await page.locator('[data-testid="mode-tab"]').all();
  const modes = await Promise.all(switcher.map((e) => e.getAttribute('data-mode')));
  expect(modes).toEqual(['ade', 'automations', 'studio', 'api', 'docker', 'git']);
  await expect(modeTab(page, 'git')).toHaveAttribute('aria-pressed', 'true');
  const tabs = page.locator('[data-testid="mode-tab"]');
  const names = ['Agents', 'Runs'];
  for (const [i, name] of names.entries()) {
    await expect(tabs.nth(i)).toHaveAccessibleName(name);
    expect((await tabs.nth(i).innerText()).trim()).toBe('');
  }
  await expect(tabs.last()).toHaveAccessibleName('Git');
  expect((await tabs.last().innerText()).trim()).toBe('');
  await modeTab(page, 'ade').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText('Agents');
});

test('a window boots into whatever mode windowsEnsure answers with, with no Git panel mounted alongside it', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.windowsEnsure, response: { mode: 'automations' } }],
  });

  await expect(modeTab(page, 'automations')).toHaveAttribute('aria-pressed', 'true');
  await expect(modeTab(page, 'git')).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('[data-testid="automations-panel"]')).toBeVisible();
  await expect(page.locator('[data-testid="automations-start"]')).toBeVisible();
  // The Git panel never mounts alongside another module's (one panel at a time).
  await expect(page.locator('[data-testid="git-panel-tab-repos"]')).toHaveCount(0);
});

test('clicking a mode tab schedules exactly one debounced windowsSetMode, never a synchronous one (P22 D12/F20, shared)', async ({
  relaunch,
}) => {
  const MODE_WRITE_DEBOUNCE_MS = 150;
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.scriptRunsRestoreState, response: { items: [] } }],
  });
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 10_000);

  const setModeCalls = () => control.log().filter((e) => e.channel === IPC.windowsSetMode);

  await modeTab(page, 'automations').click();
  expect(setModeCalls()).toHaveLength(0);
  await page.clock.runFor(MODE_WRITE_DEBOUNCE_MS - 1);
  expect(setModeCalls()).toHaveLength(0);
  await page.clock.runFor(2);
  await expect.poll(() => setModeCalls().length).toBe(1);
  expect(setModeCalls()[0]?.args).toMatchObject({ mode: 'automations' });
});

const REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

function repoRow(page: UiPage) {
  return page.locator(`[data-testid="repo-row"][data-repo-id="${REPO.id}"]`);
}

function tab(page: UiPage, kind?: string) {
  return kind
    ? page.locator(`[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="${kind}"]`)
    : page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]');
}

const TERMINAL_OPEN_OK: ControlSnapshot = {
  channel: IPC.terminalOpen,
  response: { shell: '/bin/zsh' },
};

test('round trip: a repo\'s tabs hide behind Terminal, a Terminal-module tab opens and closes out of view in Git, and Agents shows no "+"', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: adeV2Control([
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      TERMINAL_OPEN_OK,
    ]),
    gitStream: { repoId: REPO.repoId, extraResults: { 'repo.open': repoOpenOk(REPO) } },
  });

  // Git is the boot mode; opening the repo shows its pinned graph tab alone.
  await repoRow(page).click();
  await expect(tab(page)).toHaveCount(1);
  await expect(tab(page, 'repo-graph')).toHaveCount(1);

  await modeTab(page, 'automations').click();
  await expect(modeTab(page, 'automations')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-testid="automations-start"]')).toBeVisible();
  await expect(tab(page)).toHaveCount(0);

  // Opening one there is the only visible tab while Terminal stays active.
  await page.click('[data-testid="automations-start-new"]');
  await expect(tab(page, 'terminal')).toHaveCount(1);
  await expect(tab(page)).toHaveCount(1);

  await modeTab(page, 'git').click();
  await expect(modeTab(page, 'git')).toHaveAttribute('aria-pressed', 'true');
  await expect(tab(page)).toHaveCount(1);
  await expect(tab(page, 'repo-graph')).toHaveCount(1);
  await expect(tab(page, 'terminal')).toHaveCount(0);

  await modeTab(page, 'ade').click();
  await expect(modeTab(page, 'ade')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-testid="ade-view"]')).toBeVisible();
  await expect(page.locator('[data-testid="tab-strip"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="project-panel"]')).toHaveCount(0);
});
