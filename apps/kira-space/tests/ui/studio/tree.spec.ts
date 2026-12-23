import type { ControlSnapshot } from '../../ipc/support/types';
import {
  expect,
  part,
  scroll,
  settle,
  style,
  studioTest as test,
  type UiLocator,
  type UiPage,
} from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { connectFirst, connectionCreateArgs, createConnection } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { acceptConfirm } from './support/dialogs';
import {
  ANALYTICS_CHILDREN,
  ANALYTICS_PATH,
  APP_PATH,
  connectAndExpandControl,
  connectionsDisconnectSnapshot,
  DB_PATH,
  ORDER_ITEMS_PATH,
  ORDERS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
  WIDE_TABLE_PATH,
} from './support/postgresFixture';
import {
  connectionRow,
  expandRow,
  findRow,
  openRowMenu,
  settleFrames,
  treeContainer,
} from './support/tree';

// Canned ControlSnapshot responses from real captures. `opsCount()` counts `opKinds` channels in
// `control.log()`; mockRuntime has no Events.On, so a reconnect never refetches metadata.

const CONNECTION_ID = 'conn-tree';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Tree DB', 'blue');
const CONN2_ID = 'conn-tree-2';
const CONNECTION_SUMMARY_2 = postgresConnectionSummary(CONN2_ID, 'Tree DB 2', 'cyan');

const ORDER_SUMMARY_PATH = `${APP_PATH}/view:order_summary`;
const SEQUENCE_PATH = `${APP_PATH}/sequence:invoice_number_seq`;
const SEQUENCES_FOLDER_PATH = `${APP_PATH}#sequence`;

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(connectionCreateArgs('Tree DB', 'blue'), CONNECTION_SUMMARY),
  ...connectAndExpandControl(CONNECTION_ID),
  {
    channel: IPC.treeChildren,
    args: { connectionId: CONNECTION_ID, path: ANALYTICS_PATH, refresh: false },
    response: { nodes: ANALYTICS_CHILDREN, source: 'server', truncated: false },
  },
  connectionsDisconnectSnapshot(CONNECTION_ID),
  {
    channel: IPC.connectionsCreate,
    args: connectionCreateArgs('Tree DB 2', 'cyan'),
    response: CONNECTION_SUMMARY_2,
  },
  ...connectAndExpandControl(CONN2_ID),
  { channel: IPC.connectionsDelete, args: { id: CONN2_ID }, response: null },
  {
    channel: IPC.filtersReplace,
    args: { connectionId: CONNECTION_ID, visibility: { hiddenKinds: [], hiddenPaths: [] } },
    response: { hiddenKinds: [], hiddenPaths: [] },
  },
  {
    channel: IPC.filtersReplace,
    args: {
      connectionId: CONNECTION_ID,
      visibility: { hiddenKinds: ['sequence'], hiddenPaths: [] },
    },
    response: { hiddenKinds: ['sequence'], hiddenPaths: [] },
  },
  {
    channel: IPC.filtersReplace,
    args: {
      connectionId: CONNECTION_ID,
      visibility: { hiddenKinds: [], hiddenPaths: [ANALYTICS_PATH] },
    },
    response: { hiddenKinds: [], hiddenPaths: [ANALYTICS_PATH] },
  },
];

const OP_CHANNELS = new Set<string>([
  IPC.connectionsConnect,
  IPC.connectionsDisconnect,
  IPC.connectionsTest,
  IPC.treeChildren,
  IPC.treeDescribe,
  IPC.treeDefinition,
]);

function opsCount(log: { channel: string }[]): number {
  return log.filter((e) => OP_CHANNELS.has(e.channel)).length;
}

async function menuItemIds(page: UiPage): Promise<string[]> {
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

/** Scrolls `container` until `row` starts at its top edge. */
async function alignTop(container: UiLocator, row: UiLocator): Promise<void> {
  const [box, outer] = await Promise.all([row.boundingBox(), container.boundingBox()]);
  if (!box || !outer) throw new Error('expected both boxes to be measurable');
  const { top } = await scroll(container).read();
  await scroll(container).to({ top: top + box.y - outer.y });
}

async function scrollBy(container: UiLocator, delta: number): Promise<void> {
  const { top } = await scroll(container).read();
  await scroll(container).to({ top: top + delta });
}

async function scrollToEnd(container: UiLocator): Promise<void> {
  const { height } = await scroll(container).read();
  await scroll(container).to({ top: height });
}

async function expectConnectionTint(row: UiLocator): Promise<void> {
  await expect(row).toHaveAttribute('data-hue', 'blue');
  const paint = await style(row, 'background-color');
  expect([hueBand('blue').rest, hueBand('blue').hover]).toContain(paint);
  const stripe = await row.evaluate((el) => {
    const s = getComputedStyle(el, '::before');
    return { content: s.content, border: getComputedStyle(el).borderLeftWidth };
  });
  expect(stripe).toEqual({ content: 'none', border: '0px' });
}

test('project tree — expansion, caching, disconnect/reconnect, search, filters, menus', async ({
  relaunch,
}) => {
  test.setTimeout(120_000);
  const { window: page, control } = await relaunch({ control: CONTROL });

  await page.click('[data-testid="toggle-operations-panel"]');
  await expect(page.locator('[data-testid="operations-panel"]')).toBeVisible();

  await createConnection(page, 'postgres', 'Tree DB');

  const connRow = connectionRow(page);
  await connectFirst(page);

  expect(control.log().filter((e) => e.channel === IPC.connectionsConnect)).toHaveLength(1);

  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  const appRow = await expandRow(page, APP_PATH);
  await expect(appRow).toHaveAttribute('data-kind', 'schema');

  const wideTableRow = await findRow(page, WIDE_TABLE_PATH);
  await expect(wideTableRow).toHaveAttribute('data-kind', 'table');
  await expect(wideTableRow.locator('[data-testid="tree-twisty"]')).not.toBeVisible();

  await appRow.click();
  await appRow.press('ArrowLeft');
  await expect(appRow).toHaveAttribute('aria-expanded', 'false');
  await expect(wideTableRow).toHaveCount(0);
  await appRow.press('ArrowRight');
  await expect(appRow).toHaveAttribute('aria-expanded', 'true');
  await appRow.press('ArrowDown');
  await expect(appRow).toHaveAttribute('aria-selected', 'false');
  await expect(page.locator('[data-testid="tree-row"][aria-selected="true"]')).toHaveCount(1);
  await page.keyboard.press('ArrowUp');
  await expect(appRow).toHaveAttribute('aria-selected', 'true');

  const viewsFolder = await findRow(page, `${APP_PATH}#view`);
  await expect(viewsFolder).toBeVisible();
  await expect(viewsFolder).toHaveAttribute('data-kind', 'group');
  await expect(viewsFolder).toContainText('Views');
  const matviewsFolder = await findRow(page, `${APP_PATH}#matview`);
  await expect(matviewsFolder).toBeVisible();
  await expect(matviewsFolder).toContainText('Materialized views');
  const functionsFolder = await findRow(page, `${APP_PATH}#function`);
  await expect(functionsFolder).toBeVisible();
  await expect(functionsFolder).toContainText('Functions');
  const sequencesFolder = await findRow(page, SEQUENCES_FOLDER_PATH);
  await expect(sequencesFolder).toBeVisible();
  await expect(sequencesFolder).toContainText('Sequences');
  await expect(sequencesFolder).toHaveAttribute('data-kind', 'group');

  const opsBeforeFolderExpand = opsCount(control.log());
  await sequencesFolder.locator('[data-testid="tree-twisty"]').click();
  const sequenceRow = await findRow(page, SEQUENCE_PATH);
  await expect(sequenceRow).toBeVisible();
  await expect(sequenceRow).toHaveAttribute('data-kind', 'sequence');
  expect(opsCount(control.log())).toBe(opsBeforeFolderExpand);

  const opsBeforeCollapse = opsCount(control.log());
  await (await findRow(page, '')).locator('[data-testid="tree-twisty"]').click(); // collapse the whole connection
  await expandRow(page, '');
  expect(opsCount(control.log())).toBe(opsBeforeCollapse);

  await openRowMenu(page, APP_PATH);
  await page.click('[data-testid="menu-item-refresh"]');
  await expect.poll(() => opsCount(control.log())).toBe(opsBeforeCollapse + 1);

  const invalidateOnRefresh = control.log().filter((e) => e.channel === IPC.treeInvalidate);
  expect(invalidateOnRefresh.at(-1)?.args).toEqual({ connectionId: CONNECTION_ID, path: APP_PATH });

  const opsBeforeLeafRefresh = opsCount(control.log());
  const invalidateBeforeLeafRefresh = invalidateOnRefresh.length;
  await openRowMenu(page, WIDE_TABLE_PATH);
  await page.click('[data-testid="menu-item-refresh"]');
  await settle(page, 'a leaf refresh must start no tree read', 300);
  const invalidateAfterLeafRefresh = control.log().filter((e) => e.channel === IPC.treeInvalidate);
  expect(invalidateAfterLeafRefresh).toHaveLength(invalidateBeforeLeafRefresh + 1);
  expect(invalidateAfterLeafRefresh.at(-1)?.args).toEqual({
    connectionId: CONNECTION_ID,
    path: WIDE_TABLE_PATH,
  });
  expect(opsCount(control.log())).toBe(opsBeforeLeafRefresh);

  await openRowMenu(page, '');
  expect(await menuItemIds(page)).toEqual([
    'disconnect',
    'refresh',
    'edit',
    'update-credentials',
    'duplicate',
    'copy-name',
    'copy-uri',
    'filters',
    'schema',
    'open-console',
    '--separator--',
    'delete',
  ]);
  await page.keyboard.press('Escape');

  await openRowMenu(page, DB_PATH);
  expect(await menuItemIds(page)).toEqual([
    'refresh',
    'copy-name',
    'filters',
    'open-console',
    'set-as-default',
  ]);
  await page.keyboard.press('Escape');

  await openRowMenu(page, APP_PATH);
  expect(await menuItemIds(page)).toEqual([
    'refresh',
    'copy-name',
    'filters',
    'open-console',
    'set-as-default',
  ]);
  await expect(page.locator('[data-testid="menu-item-set-as-default"] .codicon-check')).toHaveCount(
    0,
  );
  await page.click('[data-testid="menu-item-set-as-default"]');

  await openRowMenu(page, DB_PATH);
  await expect(page.locator('[data-testid="menu-item-set-as-default"] .codicon-check')).toHaveCount(
    0,
  );
  await page.keyboard.press('Escape');

  await openRowMenu(page, APP_PATH);
  await expect(
    page.locator('[data-testid="menu-item-set-as-default"] .codicon-check'),
  ).toBeVisible();
  await page.keyboard.press('Escape');

  await openRowMenu(page, WIDE_TABLE_PATH);
  expect(await menuItemIds(page)).toEqual([
    'open-data',
    'open-data-new-tab',
    'open-definition',
    'open-console',
    'refresh',
    'copy-name',
    'copy-qualified-name',
    'count-rows',
    'saved-filters',
  ]);
  await page.keyboard.press('Escape');

  await openRowMenu(page, SEQUENCES_FOLDER_PATH);
  expect(await menuItemIds(page)).toEqual(['refresh', 'collapse-all']);
  await page.keyboard.press('Escape');

  await openRowMenu(page, SEQUENCE_PATH);
  expect(await menuItemIds(page)).toEqual(['copy-name', 'copy-qualified-name']);
  await page.keyboard.press('Escape');

  // Collapse to the bare connection row so a right-click well below lands on the list's empty
  // spacer, not a `.tree-row` (which stops propagation).
  await (await findRow(page, '')).locator('[data-testid="tree-twisty"]').click();
  await page.locator('[data-testid="tree-background"]').click({
    button: 'right',
    position: { x: 10, y: 200 },
  });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  expect(await menuItemIds(page)).toEqual(['new-connection', 'refresh-all', 'collapse-all']);
  await page.keyboard.press('Escape');
  await expandRow(page, ''); // restore; later steps expect it expanded

  const H = 28;
  const treeScroll = treeContainer(page);
  const stickyRows = page.locator('[data-testid="tree-sticky-row"]');

  await scroll(treeScroll).to({ top: 0 });
  await settleFrames(page);
  await expect(stickyRows).toHaveCount(0);

  await alignTop(treeScroll, await findRow(page, WIDE_TABLE_PATH));
  await settleFrames(page);
  await expect(stickyRows).toHaveCount(3);
  await expect(stickyRows.nth(0)).toHaveAttribute('data-path', '');
  await expect(stickyRows.nth(1)).toHaveAttribute('data-path', DB_PATH);
  await expect(stickyRows.nth(2)).toHaveAttribute('data-path', APP_PATH);
  await expect(stickyRows.nth(0)).toHaveAttribute('data-depth', '0');
  await expect(stickyRows.nth(1)).toHaveAttribute('data-depth', '1');
  await expect(stickyRows.nth(2)).toHaveAttribute('data-depth', '2');

  // The band pins to the top of the scrollport; catches a "sticky slot is the last child" layout.
  const treeScrollBox = await treeScroll.boundingBox();
  const firstStickyBox = await stickyRows.first().boundingBox();
  if (!treeScrollBox || !firstStickyBox) throw new Error('expected both boxes to be measurable');
  expect(Math.abs(firstStickyBox.y - treeScrollBox.y)).toBeLessThanOrEqual(1);

  await scrollToEnd(treeScroll);
  await settleFrames(page);
  const scrollportBottom = treeScrollBox.y + treeScrollBox.height;
  for (const row of await stickyRows.all()) {
    const box = await row.boundingBox();
    if (!box) throw new Error('expected a sticky row box to be measurable');
    expect(box.y + box.height).toBeLessThanOrEqual(scrollportBottom + 1);
  }
  await alignTop(treeScroll, await findRow(page, WIDE_TABLE_PATH));
  await settleFrames(page);

  await alignTop(treeScroll, sequenceRow);
  await settleFrames(page);
  await expect(stickyRows).toHaveCount(3);
  await expect(
    page.locator('[data-testid="tree-sticky-row"]', { hasText: 'Sequences' }),
  ).toHaveCount(0);

  await expect(stickyRows.last()).toHaveAttribute('data-path', APP_PATH);
  await expect(stickyRows.last()).toHaveAttribute('data-hue', /.+/);
  await expect(stickyRows.last().locator('[data-testid="tree-rail"]')).toHaveCount(0);
  await expectConnectionTint(stickyRows.last());
  await stickyRows.last().locator('[data-testid="tree-twisty"]').click();
  await expect(stickyRows).toHaveCount(0);
  await expandRow(page, APP_PATH);
  await expectConnectionTint(await findRow(page, WIDE_TABLE_PATH));

  // The band must not duplicate what the suite counts: one connection-kind row, and no sticky row
  // carries the roving tab stop.
  await alignTop(treeScroll, await findRow(page, WIDE_TABLE_PATH));
  await settleFrames(page);
  expect(await page.locator('[data-kind="connection"]').count()).toBe(1);
  expect(await page.locator('[data-testid="tree-sticky-row"][tabindex="0"]').count()).toBe(0);

  // findRow scrolls a row clear of the band first, so a click on a would-be top row succeeds
  // unretried.
  await (await findRow(page, WIDE_TABLE_PATH)).click();
  await expect(page.locator('[data-testid="context-menu"]')).toHaveCount(0);

  await scroll(treeScroll).to({ top: 0 });
  await settleFrames(page);

  await createConnection(page, 'postgres', 'Tree DB 2');

  const conn2Row = connectionRow(page, 'Tree DB 2');
  // The first connection's expanded subtree exceeds the overscan window: scroll to the bottom
  // before asserting the second exists.
  await scrollToEnd(treeScroll);
  await settleFrames(page);
  await expect(conn2Row).toBeVisible();

  // Rows are siblings, so the next row is a `+` step from a selector.
  async function expandNext(selector: string): Promise<string> {
    const row = page.locator(selector);
    await row.scrollIntoViewIfNeeded();
    await row.locator('[data-testid="tree-twisty"]').click();
    await expect(
      row.locator('[data-testid="tree-twisty"] [data-testid="tree-row-spinner"]'),
    ).toHaveCount(0, {
      timeout: 15_000,
    });
    return `${selector} + *`;
  }
  async function findFollowingGroup(start: string, label: string): Promise<UiLocator> {
    let selector = `${start} + *`;
    for (let i = 0; i < 40; i++) {
      const cur = page.locator(selector);
      await cur.scrollIntoViewIfNeeded();
      if (
        (await cur.getAttribute('data-kind')) === 'group' &&
        (await cur.innerText()).includes(label)
      ) {
        return cur;
      }
      selector = `${selector} + *`;
    }
    throw new Error(`findFollowingGroup: no "${label}" folder found after ${40} siblings`);
  }
  const conn2Selector = '[data-testid="tree-row"][data-kind="connection"]:has-text("Tree DB 2")';
  const conn2Db = await expandNext(conn2Selector); // database:kira_test (first child)
  const conn2App = `${await expandNext(conn2Db)} + *`;
  await expandNext(conn2App);
  const conn2Sequences = await findFollowingGroup(conn2App, 'Sequences');
  await conn2Sequences.locator('[data-testid="tree-twisty"]').click();
  await expect(
    conn2Sequences.locator('[data-testid="tree-twisty"] [data-testid="tree-row-spinner"]'),
  ).toHaveCount(0, {
    timeout: 15_000,
  });

  await alignTop(treeScroll, conn2Row);
  await scrollBy(treeScroll, 1);
  await settleFrames(page);
  await expect(stickyRows.first()).toContainText('Tree DB 2');

  // One row shy of the boundary: the first connection is still pinned, slot at or below zero; no
  // second header at the same offset.
  await scrollBy(treeScroll, -H);
  await settleFrames(page);
  const firstStickyBeforeHandoff = stickyRows.first();
  await expect(firstStickyBeforeHandoff).toContainText('Tree DB');
  await expect(firstStickyBeforeHandoff).not.toContainText('Tree DB 2');
  const slotBox = await firstStickyBeforeHandoff.boundingBox();
  const topPx = (slotBox?.y ?? Number.NaN) - treeScrollBox.y;
  expect(topPx).toBeLessThanOrEqual(0);

  await conn2Row.click({ button: 'right' });
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);
  await expect(conn2Row).toHaveCount(0);
  await scroll(treeScroll).to({ top: 0 });
  await settleFrames(page);

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-disconnect"]');
  await expect(connRow.locator(part('status-dot'))).toHaveAttribute('data-status', 'disconnected');

  const opsBeforeReconnect = opsCount(control.log());
  await (await findRow(page, APP_PATH)).locator('[data-testid="tree-twisty"]').click();
  const appRowAgain = await expandRow(page, APP_PATH);
  await expect(appRowAgain.locator('[data-testid="error-popover-trigger"]')).toHaveCount(0);
  await expect(connRow.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expect.poll(() => opsCount(control.log())).toBe(opsBeforeReconnect + 1);

  const analyticsRow = await findRow(page, ANALYTICS_PATH);
  await analyticsRow.locator('[data-testid="tree-twisty"]').click();
  await expect(analyticsRow.locator('[data-testid="error-popover-trigger"]')).toHaveCount(0, {
    timeout: 10_000,
  });
  await expect(await findRow(page, `${ANALYTICS_PATH}/table:events`)).toBeVisible();

  await page.click('[data-testid="toggle-search"]');
  await page.fill('[data-testid="tree-search"]', 'order');
  await expect(page.locator('[data-testid="search-incomplete-note"]')).toBeVisible();
  await expect(await findRow(page, ORDER_ITEMS_PATH)).toBeVisible();
  await expect(await findRow(page, ORDERS_PATH)).toBeVisible();
  await expect(await findRow(page, ORDER_SUMMARY_PATH)).toBeVisible();
  expect(await page.locator(`[data-path="${WIDE_TABLE_PATH}"]`).count()).toBe(0);

  await page.click('[aria-label="Clear search"]');
  await expect(page.locator('[data-testid="search-incomplete-note"]')).toHaveCount(0);
  await expect(await findRow(page, WIDE_TABLE_PATH)).toBeVisible();

  const filtersDialog = page.locator('[data-testid="filters-dialog"]');
  function filterKindRow(kind: string) {
    return page.locator(`[data-testid="filter-kind-row-${kind}"]`);
  }
  // Reka's CheckboxRoot renders `<button role="checkbox">`, not a native input.
  function filterKindCheckbox(kind: string) {
    return filterKindRow(kind).locator('[data-slot="checkbox"]');
  }
  function filterObjectRow(path: string) {
    return page.locator(`[data-testid="filter-object-row"][data-path="${path}"]`);
  }
  function filterObjectCheckbox(path: string) {
    return filterObjectRow(path).locator('[data-slot="checkbox"]');
  }
  async function openFilters(path: string): Promise<void> {
    await openRowMenu(page, path);
    await page.click('[data-testid="menu-item-filters"]');
    await expect(filtersDialog).toBeVisible();
  }
  async function saveFilters(): Promise<void> {
    await page
      .locator('[data-slot="dialog-footer"]')
      .getByRole('button')
      .filter({ hasText: 'Save' })
      .click();
    await expect(filtersDialog).toHaveCount(0);
  }
  async function cancelFilters(dirty: boolean): Promise<void> {
    await page.click('[data-testid="filters-dialog-close"]');
    if (dirty) await page.click('[data-testid="confirm-dialog-confirm"]');
    await expect(filtersDialog).toHaveCount(0);
  }

  const opsBeforeDialog = opsCount(control.log());
  await openFilters(APP_PATH);
  await expect(filterObjectRow(APP_PATH)).toBeVisible();
  await expect(page.locator('[data-testid="filters-preview"]')).toBeVisible();
  await expect(page.locator('.cached-note')).toContainText('Only cached nodes are listed');
  await filterObjectRow(APP_PATH).locator('[data-testid="tree-twisty"]').click();
  await expect(filterObjectRow(WIDE_TABLE_PATH)).toBeVisible();
  await filterObjectCheckbox(APP_PATH).click();
  await expect(filterObjectRow(APP_PATH)).toHaveAttribute('data-state', 'off');
  await cancelFilters(true);
  expect(opsCount(control.log())).toBe(opsBeforeDialog);
  await openFilters(APP_PATH);
  await expect(filterObjectCheckbox(APP_PATH)).toBeChecked();
  await expect(filterObjectRow(APP_PATH)).toHaveAttribute('data-state', 'on');
  await cancelFilters(false);

  await openFilters(APP_PATH);
  await filterObjectCheckbox(APP_PATH).click();
  await filterObjectCheckbox(ANALYTICS_PATH).click();
  await expect(filterObjectRow(DB_PATH)).toHaveAttribute('data-state', 'partial');
  await filterObjectCheckbox(DB_PATH).click();
  await expect(filterObjectRow(APP_PATH)).toHaveAttribute('data-state', 'on');
  await expect(filterObjectRow(ANALYTICS_PATH)).toHaveAttribute('data-state', 'on');
  await saveFilters();

  // Unticking a type hides its objects and folder; a node hidden by kind says so; the strip counts
  // what the tree shows.
  await openFilters(APP_PATH);
  await filterKindCheckbox('sequence').click();
  await expect(filterKindRow('sequence')).toHaveAttribute('data-state', 'off');
  await filterObjectRow(APP_PATH).locator('[data-testid="tree-twisty"]').click();
  await expect(filterObjectCheckbox(SEQUENCE_PATH)).toBeDisabled();
  await expect(filterObjectRow(SEQUENCE_PATH)).toHaveAttribute('data-state', 'off');
  await page.mouse.move(0, 0);
  await filterObjectRow(SEQUENCE_PATH).locator('.object-checkbox-label').hover();
  await expect(page.locator('[data-slot="tooltip-content"]')).not.toHaveCount(0);
  await expect(page.locator('[data-slot="tooltip-content"]')).not.toHaveText('');
  await page.mouse.move(0, 0);
  const previewBefore = await page.locator('[data-testid="filters-preview"]').innerText();
  const [shownBefore, totalBefore] = [...previewBefore.matchAll(/\d+/g)].map((m) => Number(m[0]));
  await saveFilters();

  expect(await page.locator(`[data-path="${SEQUENCE_PATH}"]`).count()).toBe(0);
  expect(await page.locator(`[data-path="${SEQUENCES_FOLDER_PATH}"]`).count()).toBe(0);
  await expect(await findRow(page, `${APP_PATH}#view`)).toBeVisible();
  await expect(await findRow(page, `${APP_PATH}#function`)).toBeVisible();
  expect(shownBefore).toBeLessThan(totalBefore);

  await openFilters(APP_PATH);
  await filterKindCheckbox('sequence').click();
  await saveFilters();
  expect(await page.locator(`[data-path="${SEQUENCES_FOLDER_PATH}"]`).count()).toBeGreaterThan(0);

  await openFilters(DB_PATH);
  await page.fill('[data-testid="filter-name-input"]', 'analyt');
  await expect(filterObjectRow(ANALYTICS_PATH)).toBeVisible();
  await expect(filterObjectRow(APP_PATH)).toHaveCount(0);
  await page.fill('[data-testid="filter-name-input"]', '.*');
  await expect(page.locator('[data-testid="filter-object-row"]')).toHaveCount(0);
  await cancelFilters(false);

  const opsBeforeFilter = opsCount(control.log());
  await openFilters('');
  await filterObjectRow(DB_PATH).locator('[data-testid="tree-twisty"]').click();
  await filterObjectCheckbox(ANALYTICS_PATH).click();
  await expect(filterObjectRow(APP_PATH)).toHaveAttribute('data-state', 'on');
  await saveFilters();

  expect(await page.locator(`[data-path="${ANALYTICS_PATH}"]`).count()).toBe(0);
  expect(await page.locator(`[data-path="${APP_PATH}"]`).count()).toBeGreaterThan(0);
  expect(opsCount(control.log())).toBe(opsBeforeFilter);
});

test('filters dialog — a never-expanded connection seeds the draft from the saved set, so Save does not wipe it', async ({
  relaunch,
}) => {
  const SAVED = { hiddenKinds: ['sequence'], hiddenPaths: [ANALYTICS_PATH] };
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [CONNECTION_SUMMARY] },
      { channel: IPC.filtersList, args: { connectionId: CONNECTION_ID }, response: SAVED },
      {
        channel: IPC.filtersReplace,
        args: { connectionId: CONNECTION_ID, visibility: SAVED },
        response: SAVED,
      },
    ],
  });

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-filters"]');
  await expect(page.locator('[data-testid="filters-error"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="filters-save"]')).toBeEnabled();
  await page.click('[data-testid="filters-save"]');
  await expect(page.locator('[data-slot="dialog-content"]')).toHaveCount(0);

  const replaces = control.log().filter((e) => e.channel === IPC.filtersReplace);
  expect(replaces).toHaveLength(1);
  expect(replaces[0].args).toEqual({ connectionId: CONNECTION_ID, visibility: SAVED });
});

test('a failing tree menu action reports on the row and the error popover opens and closes', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [CONNECTION_SUMMARY] },
      {
        channel: IPC.connectionsDelete,
        args: { id: CONNECTION_ID },
        response: null,
        error: { code: 'E_BUSY', message: 'database is locked' },
      },
    ],
  });

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-delete"]');
  await acceptConfirm(page);

  const trigger = connectionRow(page).locator('[data-testid="error-popover-trigger"]');
  await expect(trigger).toContainText('database is locked');
  await trigger.click();
  const popover = page.locator('[data-testid="error-popover"]');
  await expect(popover).toBeVisible();
  await popover.getByRole('button', { name: 'Close' }).click();
  await expect(popover).toHaveCount(0);
});

// A table whose adapter reports hasChildren (a partitioned table) expands lazily to partitions;
// double-click still opens its data tab.
test('a partitioned table expands to its partitions on demand and still opens its data tab', async ({
  relaunch,
}) => {
  const fixture = orderItemsFixture(CONNECTION_ID);
  const partitions = ['order_items_2024', 'order_items_2025'].map((name) => ({
    kind: 'table',
    name,
    path: `${APP_PATH}/table:${name}`,
    hasChildren: false,
  }));
  const control: ControlSnapshot[] = [
    ...newConnectionControl(connectionCreateArgs('Tree DB', 'blue'), CONNECTION_SUMMARY),
    ...fixture.control.map((snap) => {
      const args = snap.args as { path?: string } | undefined;
      if (snap.channel !== IPC.treeChildren || args?.path !== APP_PATH) return snap;
      const response = snap.response as { nodes: { path: string }[] };
      return {
        ...snap,
        response: {
          ...response,
          nodes: response.nodes.map((n) =>
            n.path === ORDER_ITEMS_PATH ? { ...n, hasChildren: true } : n,
          ),
        },
      };
    }),
    {
      channel: IPC.treeChildren,
      args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, refresh: false },
      response: { nodes: partitions, source: 'server', truncated: false },
    },
  ];
  const { window: page } = await relaunch({ control, stream: fixture.port });

  await createConnection(page, 'postgres', 'Tree DB');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, APP_PATH);

  const parent = await findRow(page, ORDER_ITEMS_PATH);
  const partitionRow = page.locator(
    `[data-testid="tree-row"][data-path="${APP_PATH}/table:order_items_2024"]`,
  );
  await expect(partitionRow).toHaveCount(0);

  const parentLevel = Number(await parent.getAttribute('aria-level'));
  await expandRow(page, ORDER_ITEMS_PATH);
  await expect(partitionRow).toHaveCount(1);
  await expect(partitionRow).toHaveAttribute('aria-level', String(parentLevel + 1));

  await parent.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
});
