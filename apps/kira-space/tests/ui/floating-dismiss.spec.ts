import type { ControlSnapshot } from '../ipc/support/types';
import { expect, part, settle, studioTest, test, type UiPage } from './fixtures';
import {
  connectAndExpand,
  connectionCreateArgs,
  openConsoleFromMenu,
} from './studio/support/connect';
import { newConnectionControl } from './studio/support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './studio/support/postgresFixture';
import { adeFixture, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { gitOp } from './support/dbOps';
import {
  COMMIT_DETAIL,
  openPortGraph,
  openRefsPopover,
  PICKER_RESULTS,
  rootRow,
  SHA_A,
  singleRowChunks,
} from './support/gitUiPortFixtures';
import { IPC } from './support/ipcChannels';

// How every floating surface is dismissed, one case per kind. Nothing here reaches the backend.

const t = (id: string) => `[data-testid="${id}"]`;
const AUTOMATIONS_TAB = '[data-testid="mode-tab"][data-mode="automations"]';

const RUNNING: ControlSnapshot[] = [
  {
    channel: IPC.opsRecent,
    response: [
      gitOp({
        id: 'op-push',
        startedAt: new Date().toISOString(),
        durationMs: null,
        kind: 'push',
        status: 'running',
        command: 'git push',
        subject: 'origin',
      }),
    ],
  },
];

async function clickAt(page: UiPage, testid: string, x = 0.5, y = 0.5): Promise<void> {
  const box = await page.locator(t(testid)).boundingBox();
  if (!box) throw new Error(`${testid} has no box`);
  await page.mouse.click(box.x + box.width * x, box.y + box.height * y);
}

test('popover: Escape and an outside press close it, Escape gives the focus back', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: RUNNING });
  const opener = page.locator(t('status-ops'));
  const popover = page.locator(t('status-ops-popover'));

  await opener.focus();
  await page.keyboard.press('Enter');
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  await expect(opener).toBeFocused();

  await opener.click();
  await expect(popover).toBeVisible();
  await page.locator(AUTOMATIONS_TAB).click();
  await expect(popover).toHaveCount(0);
});

test('picker: Escape and an outside press close the branch panel', async ({ relaunch }) => {
  const page = await openRefsPopover(relaunch);
  const panel = page.getByRole('dialog');
  const trigger = page.locator(t('branch-trigger'));
  await page.keyboard.press('Escape');
  await expect(panel).toHaveCount(0);

  // The graph takes the focus back itself.
  await trigger.click();
  await expect(panel).toBeVisible();
  await page.locator(AUTOMATIONS_TAB).click();
  await expect(panel).toHaveCount(0);
});

test('menu over the branch panel: a press on the panel closes the menu alone', async ({
  relaunch,
}) => {
  const page = await openRefsPopover(relaunch);
  const panel = page.getByRole('dialog');
  await page.locator('[data-row-id="branch:refs/heads/main"]').click({ button: 'right' });
  const menu = page.locator(t('context-menu'));
  await expect(menu).toBeVisible();

  await page.locator('[aria-label="Filter branches"]').click({ force: true });
  await expect(menu).toHaveCount(0);
  await expect(panel).toBeVisible();
});

test('menu: Escape gives the focus back, an outside press closes it', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: RUNNING });
  await page.click(t('toggle-operations-panel'));
  const facet = page.locator(t('ops-facet'));
  const menu = page.locator(t('context-menu'));

  await facet.focus();
  await page.keyboard.press('Enter');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(facet).toBeFocused();

  await facet.click();
  await expect(menu).toBeVisible();
  await clickAt(page, 'status-bar');
  await expect(menu).toHaveCount(0);
});

test('select in a popover: each press or Escape closes the top one', async ({ relaunch }) => {
  const hosts = contract<{ id: string; name: string }[]>('hosts', 'HostsService.List#connected');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.hostsList, response: hosts },
    { channel: IPC.adeTaskCreateTask, response: adeFixture('task') },
  ]);
  const popover = page.locator(t('ade-add-popover'));

  // The open list draws in the library, unmarked: the popover staying open is what shows it.
  await page.locator(t('ade-add')).click();
  await page.locator(t('host-picker')).click();
  await page.keyboard.press('Escape');
  await settle(page, 'a close of the popover would draw in the next frame');
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);

  await page.locator(t('ade-add')).click();
  await page.locator(t('host-picker')).click();
  const box = await popover.boundingBox();
  if (!box) throw new Error('the popover has no box');
  const beside = { x: box.x - 20, y: box.y + box.height / 2 };
  await page.mouse.click(beside.x, beside.y);
  await settle(page, 'a close of the popover would draw in the next frame');
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
});

test('result list: an outside press or Escape closes it and the field keeps the query', async ({
  relaunch,
}) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, 'A commit')]),
    results: PICKER_RESULTS,
  });
  const row = page.locator(`${t('commit-grid')} ${part('grid-row')}[data-row="0"]`);
  await expect(row).toBeVisible();
  await row.click();
  await page.keyboard.press('Control+f');
  const input = page.locator(`${t('search-input')} [role="combobox"]`);
  const results = page.locator(t('search-results'));

  await input.fill('feature');
  await expect(results).toBeVisible();
  await page.locator(AUTOMATIONS_TAB).hover();
  await clickAt(page, 'status-bar');
  await expect(results).toHaveCount(0);
  await expect(input).toHaveValue('feature');

  await input.fill('commit');
  await expect(results).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(results).toHaveCount(0);
  await expect(input).toBeFocused();
});

test('sheet: a press beside it or Escape closes the commit pane', async ({ relaunch }) => {
  const page = await openPortGraph(relaunch, {
    chunks: singleRowChunks([rootRow(SHA_A, COMMIT_DETAIL.subject)]),
    results: { 'commit.detail': COMMIT_DETAIL },
  });
  const pane = page.locator(t('detail-region'));
  const row = page.locator(`${t('commit-grid')} ${part('grid-row')}[data-row="0"]`);
  // Narrow enough to lay the pane over the graph.
  await page.setViewportSize({ width: 760, height: 700 });
  await expect(row).toBeVisible();

  await row.click();
  await expect(pane).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(pane).toHaveCount(0);

  await row.click();
  await expect(pane).toBeVisible();
  await clickAt(page, 'commit-grid', 0.03, 0.5);
  await expect(pane).toHaveCount(0);
});

studioTest(
  'name prompt over saved queries: it takes every press, the popover stays',
  async ({ relaunch }) => {
    const id = 'conn-floating';
    const fixture = orderItemsFixture(id);
    const { window: page } = await relaunch({
      control: [
        ...newConnectionControl(
          connectionCreateArgs('Floating DB', 'green'),
          postgresConnectionSummary(id, 'Floating DB', 'green'),
        ),
        ...fixture.control,
        {
          channel: IPC.queriesListConsole,
          args: { connectionId: id, path: ORDER_ITEMS_PATH },
          response: [],
        },
      ],
      stream: fixture.port,
    });
    await connectAndExpand(page, 'Floating DB', 'green');
    await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
    const saved = page.locator(t('console-saved-menu'));
    const prompt = page.locator(t('text-prompt'));
    await page.click(t('console-saved-toggle'));
    await page.click(t('console-save-current'));
    await expect(prompt).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(prompt).toHaveCount(0);
    await expect(saved).toBeVisible();

    await page.click(t('console-save-current'));
    await expect(prompt).toBeVisible();
    await clickAt(page, 'status-bar');
    await expect(prompt).toHaveCount(0);
    await expect(saved).toBeVisible();

    // The popover lies under the prompt's scrim: a press where it draws is a press on the scrim.
    await page.click(t('console-save-current'));
    await expect(prompt).toBeVisible();
    await clickAt(page, 'console-saved-menu', 0.1, 0.1);
    await expect(prompt).toHaveCount(0);
    await expect(saved).toBeVisible();

    await page.click(t('console-save-current'));
    await page.locator(t('text-prompt-input')).fill('kept');
    await clickAt(page, 'status-bar');
    await settle(page, 'a close would draw in the next frame');
    await expect(prompt).toBeVisible();
    await expect(saved).toBeVisible();
  },
);

test('tooltip: Escape and an opened menu hide it', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: RUNNING });
  await page.click(t('toggle-operations-panel'));
  const row = page.locator(t('op-row')).first();
  await row.click();
  const tip = page.locator('[data-slot="tooltip-content"]');

  await page.locator(t('ops-clear')).hover();
  await expect(tip).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(tip).toHaveCount(0);

  await page.locator(t('ops-facet')).hover();
  await page.locator(t('ops-clear')).hover();
  await expect(tip).toBeVisible();
  await row.focus();
  await page.keyboard.press('Shift+F10');
  await expect(page.locator(t('context-menu'))).toBeVisible();
  await settle(page, 'the card under the menu draws nothing from the next frame');
  await expect(tip).toHaveCount(0);
});
