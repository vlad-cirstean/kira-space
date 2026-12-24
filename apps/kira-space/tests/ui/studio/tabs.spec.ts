import { dragTab } from '@workbench/testing/ui/drag';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, scroll, style, studioTest as test, type UiPage } from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { attributeOfEach } from './support/attributes';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { tabLocator } from './support/tabs';
import { findRow, openRowMenu } from './support/tree';

const CONNECTION_ID = 'conn-tabs';
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Tabs DB', 'blue');

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(connectionCreateArgs('Tabs DB'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

async function menuItemIds(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<string[]> {
  const menu = page.locator('[data-testid="context-menu"]');
  const items = await menu
    .locator(
      '[data-testid^="menu-item-"]:not([data-testid$="-shortcut"]), [data-slot="dropdown-menu-separator"]',
    )
    .all();
  return Promise.all(
    items.map(async (el) =>
      (await el.getAttribute('data-slot')) === 'dropdown-menu-separator'
        ? '--separator--'
        : ((await el.getAttribute('data-testid')) ?? '').replace('menu-item-', ''),
    ),
  );
}

async function createAndConnect(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<void> {
  await connectAndExpand(page, 'Tabs DB');
}

test('tabs — independent state, context menu, colours', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await createAndConnect(page);

  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRow.dblclick(); // tab 1

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]'); // tab 2, now active

  const tabs = page.locator('[data-testid="tab"]');
  await expect(tabs).toHaveCount(2);
  const tab1Id = await tabs.nth(0).getAttribute('data-tab-id');
  const tab2Id = await tabs.nth(1).getAttribute('data-tab-id');
  if (!tab1Id || !tab2Id) throw new Error('expected two tab ids');

  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await page.click('[data-testid="page-size-1000"]');
  await expect(page.locator('[data-testid="page-size-1000"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  await tabLocator(page, tab1Id).click();
  await expect(page.locator('[data-testid="page-size-100"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  await tabLocator(page, tab1Id).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  expect(await menuItemIds(page)).toEqual([
    'close',
    'close-others',
    'close-to-the-right',
    'close-all',
    '--separator--',
    'duplicate-tab',
    'move-to-new-window',
    'copy-name',
    'reveal-in-project-panel',
  ]);
  await page.keyboard.press('Escape');

  await tabLocator(page, tab1Id).click({ button: 'right' });
  await page.click('[data-testid="menu-item-duplicate-tab"]');
  await expect(tabs).toHaveCount(3);
  const tab3Id = await tabs.nth(2).getAttribute('data-tab-id');
  if (!tab3Id) throw new Error('expected a third tab id');
  await expect(page.locator('[data-testid="page-size-100"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  await (await findRow(page, '')).locator('[data-testid="tree-twisty"]').click();
  await tabLocator(page, tab3Id).click({ button: 'right' });
  await page.click('[data-testid="menu-item-reveal-in-project-panel"]');
  await expect(await findRow(page, ORDER_ITEMS_PATH)).toHaveAttribute('aria-selected', 'true', {
    timeout: 10_000,
  });

  await tabLocator(page, tab3Id).click({ button: 'right' });
  await page.click('[data-testid="menu-item-close-others"]');
  await expect(tabs).toHaveCount(1);
  await expect(tabLocator(page, tab3Id)).toBeVisible();

  const orderItemsRowAgain = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRowAgain.dblclick(); // reuses/activates the same-target tab (tab 3)
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(tabs).toHaveCount(2);
  await tabs.first().click({ button: 'right' });
  await page.click('[data-testid="menu-item-close-to-the-right"]');
  await expect(tabs).toHaveCount(1);

  await tabs.first().click({ button: 'right' });
  await page.click('[data-testid="menu-item-close-all"]');
  await expect(tabs).toHaveCount(0);
  await expect(page.locator('[data-testid="tab-strip-empty"]')).toBeVisible();
  await expect(page.locator('[data-testid="main-view"]')).toContainText('Kira Space');

  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  const tab = page.locator('[data-testid="tab"]');
  await expect(tab).toHaveAttribute('data-color', 'blue');
  await expect(tab).toHaveAttribute('data-hue', 'blue');
  await expect(page.locator('[data-testid="view-head"]')).toHaveCSS(
    'background-color',
    hueBand('blue').rest,
  );

  // The colour lives in the connection's file: an edit there reaches the open tab.
  await emitWailsEvent(page, IPC.connectionsChanged, [{ ...CONNECTION_SUMMARY, color: 'magenta' }]);
  await expect(tab).toHaveAttribute('data-color', 'magenta');
  await expect(tab).toHaveAttribute('data-hue', 'magenta');
  await expect(tab).toHaveCSS('background-color', hueBand('magenta').hover);
  await expect(page.locator('[data-testid="view-head"]')).toHaveCSS(
    'background-color',
    hueBand('magenta').rest,
  );
});

async function openTwelveTabs(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const { window: page } = await relaunch({ control: CONTROL });
  await createAndConnect(page);
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  for (let i = 0; i < 12; i++) {
    await orderItemsRow.click({ button: 'right' });
    await page.click('[data-testid="menu-item-open-data-new-tab"]');
  }
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(12);
  return page;
}

test('the overflowing tab strip does not hide its overflow', { tag: '@web' }, async ({
  relaunch,
}) => {
  const page = await openTwelveTabs(relaunch);
  const strip = page.locator('[data-testid="tab-strip-row"]');
  expect(await style(strip, 'overflow-x')).not.toBe('hidden');
});

test('the tab strip scrolls once tabs overflow it (P31 D6/D7)', async ({ relaunch }) => {
  const page = await openTwelveTabs(relaunch);
  const strip = page.locator('[data-testid="tab-strip-row"]');
  const { width: scrollWidth, clientWidth } = await scroll(strip).read();
  expect(scrollWidth).toBeGreaterThan(clientWidth);

  const left = () =>
    scroll(strip)
      .read()
      .then((s) => s.left);
  // The newest tab is active and revealed: rewind first, so a forward wheel has room.
  await strip.hover();
  await page.mouse.wheel(0, -4000);
  await expect.poll(left).toBe(0);
  await page.mouse.wheel(0, 300);
  await expect.poll(left).toBeGreaterThan(0);

  await page.locator('[data-testid="tab"]').first().click();
  await expect
    .poll(async () => {
      const box = await page.locator('[data-testid="tab"]').first().boundingBox();
      const stripBox = await strip.boundingBox();
      if (!box || !stripBox) return false;
      return box.x >= stripBox.x;
    })
    .toBe(true);
});

/** Sortable's ghost class, which no tab keeps once the drop lands. */
async function expectNoGhostTab(page: UiPage): Promise<void> {
  for (const tab of await page.locator('[data-testid="tab"]').all()) {
    await expect(tab).not.toHaveAttribute('data-dragging', 'true');
  }
}

test('tab strip: drag reorders tabs; click, middle-click and close still work (P137)', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: CONTROL });
  await createAndConnect(page);
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  for (let i = 0; i < 3; i++) {
    await orderItemsRow.click({ button: 'right' });
    await page.click('[data-testid="menu-item-open-data-new-tab"]');
  }
  const chips = page.locator('[data-testid="tab-strip-row"] [data-testid="tab"]');
  await expect(chips).toHaveCount(3);
  const rowOrder = () => attributeOfEach(chips, 'data-tab-id');
  const [a, b, c] = (await rowOrder()) as string[];

  await dragTab(page, tabLocator(page, c), tabLocator(page, a));
  await expect.poll(rowOrder).toEqual([c, a, b]);
  await expectNoGhostTab(page);
  await expect
    .poll(() => {
      const saves = control.log().filter((e) => e.channel === IPC.tabsSave);
      const args = saves[saves.length - 1]?.args as { tabs: { id: string }[] } | undefined;
      return args?.tabs.map((t) => t.id) ?? null;
    })
    .toEqual([c, a, b]);

  await dragTab(page, tabLocator(page, c), tabLocator(page, b));
  await expect.poll(rowOrder).toEqual([a, b, c]);
  await expectNoGhostTab(page);

  await tabLocator(page, a).getByRole('button').first().click();
  await expect(tabLocator(page, a)).toHaveAttribute('data-active', 'true');
  await tabLocator(page, b).getByRole('button').first().click({ button: 'middle' });
  await expect(tabLocator(page, b)).toHaveCount(0);
  await expect.poll(rowOrder).toEqual([a, c]);
  await tabLocator(page, a).locator('[data-testid="tab-close"]').click();
  await expect(tabLocator(page, a)).toHaveCount(0);
  await expect.poll(rowOrder).toEqual([c]);
});
