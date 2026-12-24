import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../mockRuntime';
import { wired } from './automationsWire';
import type { ScenarioEnv } from './env';
import { customScript, scriptCollection } from './scriptFixtures';

type Env = ScenarioEnv<
  | 'customScriptsList'
  | 'scriptRunsRestoreState'
  | 'customScriptsReorder'
  | 'customScriptsReorderCollections'
>;

export interface Options {
  extraBase: readonly ControlSnapshot[];
  modeTab: (page: UiPage) => UiLocator;
}

const SNAPSHOT = {
  collections: [scriptCollection('X', 0), scriptCollection('Y', 1)],
  scripts: [
    customScript('s1', '', 0),
    customScript('s2', '', 1),
    customScript('s3', '', 2),
    customScript('t1', 'X', 3),
    customScript('t2', 'X', 4),
  ],
};

const groupIds = async (page: UiPage) => {
  const groups = await page.locator('[data-testid="script-group"]').all();
  return Promise.all(groups.map((group) => group.getAttribute('data-name')));
};
const calls = (control: { log(): { channel: string; args?: unknown }[] }, channel: string) =>
  control
    .log()
    .filter((e) => e.channel === channel)
    .map((e) => e.args);
const row = (page: UiPage, id: string) => page.locator(`[data-testid="script-${id}"]`);
const header = (page: UiPage, name: string) =>
  page.locator(`[data-testid="script-group"][data-name="${name}"]`);
const menuItem = (page: UiPage, id: string) => page.locator(`[data-testid="menu-item-${id}"]`);

// Backend half: termflow TestScriptOrder (Reorder, ReorderCollections); its contract fixes the call
// shapes.
export function registerOrderScenarios(env: Env, options: Options): void {
  const { ipc: IPC } = env;
  const test = wired(env.test);

  const LIST: ControlSnapshot = {
    channel: IPC.customScriptsList,
    response: SNAPSHOT,
  };
  const BASE = [
    ...options.extraBase,
    { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
    LIST,
  ];
  async function openPanel(page: UiPage): Promise<void> {
    await options.modeTab(page).click();
    await expect(page.locator('[data-testid="automations-panel"]')).toBeVisible();
  }

  test('script and collection menus have no Move items; Alt+ArrowDown moves nothing', async ({
    relaunch,
  }) => {
    const { window: page, control } = await relaunch({ control: BASE });
    await openPanel(page);

    await row(page, 's1').click({ button: 'right' });
    await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
    await expect(menuItem(page, 'move-to-collection')).toBeVisible();
    await expect(menuItem(page, 'remove')).toBeVisible();
    await expect(menuItem(page, 'move-up')).toHaveCount(0);
    await expect(menuItem(page, 'move-down')).toHaveCount(0);
    await page.keyboard.press('Escape');

    await header(page, 'X').click({ button: 'right' });
    await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
    await expect(menuItem(page, 'delete')).toBeVisible();
    await expect(menuItem(page, 'move-up')).toHaveCount(0);
    await expect(menuItem(page, 'move-down')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

    await row(page, 's1').focus();
    await page.keyboard.press('Alt+ArrowDown');
    await header(page, 'X').focus();
    await page.keyboard.press('Alt+ArrowDown');
    // Key events run in order, so a settled order proves both chords were handled.
    await expect(row(page, 's1')).toBeVisible();
    expect(calls(control, IPC.customScriptsReorder)).toHaveLength(0);
    expect(calls(control, IPC.customScriptsReorderCollections)).toHaveLength(0);
    expect(await groupIds(page)).toEqual(['X', 'Y']);
  });
}
