import { sortableHover } from '@workbench/testing/ui/drag';
import { registerOrderScenarios } from '@workbench/testing/ui/scenarios/automationsOrder';
import { completing } from '@workbench/testing/ui/scenarios/automationsWire';
import { studioTest as baseTest, expect, type UiLocator, type UiPage } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { modeTab } from './support/apiMode';
import { attributeOfEach } from './support/attributes';

const test = baseTest.extend({
  relaunch: async ({ relaunch }, use) => {
    await use(completing(relaunch));
  },
});

const NOW = '2026-01-01T00:00:00.000Z';

function script(id: string, collection: string, sortOrder: number) {
  return {
    id,
    kind: 'script',
    params: [],
    smart: null,
    name: `Job ${id}`,
    command: `echo ${id}`,
    workingDir: '/tmp/demo-repo',
    dirMode: 'fixed',
    useAdeDir: false,
    color: 'green',
    collection,
    schedule: null,
    savedSecrets: [],
    sortOrder,
    createdAt: NOW,
    updatedAt: NOW,
    environment: '',
    mcp: null,
  };
}
const collection = (name: string, sortOrder: number) => ({ name, sortOrder });

const SNAPSHOT = {
  collections: [collection('X', 0), collection('Y', 1)],
  scripts: [
    script('s1', '', 0),
    script('s2', '', 1),
    script('s3', '', 2),
    script('t1', 'X', 3),
    script('t2', 'X', 4),
  ],
};
const LIST = { channel: IPC.customScriptsList, response: SNAPSHOT };

const scriptIds = (page: UiPage, scope: string) =>
  attributeOfEach(page.locator(`${scope} [data-nav-key^="script:"]`), 'data-nav-key');
const groupIds = (page: UiPage) =>
  attributeOfEach(page.locator('[data-testid="script-group"]'), 'data-name');
const calls = (
  control: { log(): { channel: string; args?: unknown }[] },
  channel: string,
): unknown[] =>
  control
    .log()
    .filter((e) => e.channel === channel)
    .map((e) => e.args);

async function open(page: UiPage): Promise<void> {
  await modeTab(page, 'automations').click();
  await expect(page.locator('[data-testid="automations-panel"]')).toBeVisible();
}

// `landed` asserts the dragged row reached its slot; if not, the pointer leaves and re-enters the
// target.
async function drag(
  page: UiPage,
  from: UiLocator,
  to: UiLocator,
  landed?: () => Promise<void>,
): Promise<void> {
  const src = await from.boundingBox();
  const dst = await to.boundingBox();
  if (!src || !dst) throw new Error('row has no box');
  const home = { x: src.x + src.width / 2, y: src.y + src.height / 2 };
  const drop = { x: dst.x + dst.width / 2, y: dst.y + dst.height * 0.25 };
  await sortableHover(page, home, drop);
  if (landed) {
    await expect(async () => {
      try {
        await landed();
      } catch (err) {
        await page.mouse.move(home.x, home.y, { steps: 5 });
        await page.mouse.move(drop.x, drop.y, { steps: 15 });
        throw err;
      }
    }).toPass({ timeout: 15_000 });
  }
  await page.mouse.up();
}

const row = (page: UiPage, id: string) => page.locator(`[data-testid="script-${id}"]`);
const header = (page: UiPage, name: string) =>
  page.locator(`[data-testid="script-group"][data-name="${name}"]`);

test('drag reorders ungrouped scripts, a collection own scripts and the collections', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      LIST,
      { channel: IPC.customScriptsReorder, args: { collection: '', ids: ['s3', 's1', 's2'] } },
      { channel: IPC.customScriptsReorder, args: { collection: 'X', ids: ['t2', 't1'] } },
      { channel: IPC.customScriptsReorderCollections, args: { names: ['Y', 'X'] } },
    ],
  });
  await open(page);

  await drag(page, row(page, 's3'), row(page, 's1'));
  await expect
    .poll(() => scriptIds(page, '[data-testid="script-list"] > div:first-child'))
    .toEqual(['script:s3', 'script:s1', 'script:s2']);
  expect(calls(control, IPC.customScriptsReorder)).toEqual([
    {
      ...contract<object>('script-order', 'args:CustomScriptsService.Reorder#ungrouped'),
      collection: '',
      ids: ['s3', 's1', 's2'],
    },
  ]);

  await drag(page, row(page, 't2'), row(page, 't1'));
  await expect
    .poll(() => calls(control, IPC.customScriptsReorder)[1])
    .toEqual({
      ...contract<object>('script-order', 'args:CustomScriptsService.Reorder#collection'),
      collection: 'X',
      ids: ['t2', 't1'],
    });

  await drag(page, header(page, 'Y'), header(page, 'X'), () =>
    expect(page.locator('[data-group-entry]').first()).toHaveClass(/opacity-50/, { timeout: 500 }),
  );
  await expect.poll(() => groupIds(page)).toEqual(['Y', 'X']);
  expect(calls(control, IPC.customScriptsReorderCollections)).toEqual([
    {
      ...contract<object>('script-order', 'args:CustomScriptsService.ReorderCollections'),
      names: ['Y', 'X'],
    },
  ]);
});

test('an active search pauses drag', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.scriptRunsRestoreState, response: { items: [] } }, LIST],
  });
  await open(page);

  await page.click('[data-testid="toggle-search"]');
  await page.fill('[data-testid="tree-search"]', 'echo');
  await expect(row(page, 't2')).toBeVisible();
  await drag(page, row(page, 's3'), row(page, 's1'));
  await drag(page, row(page, 't2'), row(page, 't1'));
  await expect(row(page, 's3')).toBeVisible();
  expect(calls(control, IPC.customScriptsReorder)).toHaveLength(0);
});

registerOrderScenarios(
  { test, contract, ipc: IPC },
  { extraBase: [], modeTab: (page) => modeTab(page, 'automations') },
);
