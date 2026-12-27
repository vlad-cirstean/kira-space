import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import {
  clipboard,
  expect,
  part,
  scroll,
  settle,
  studioTest as test,
  type UiLocator,
  type UiPage,
} from '../fixtures';
import { expectResponsive, resetFreezeProbe } from '../support/freezeProbe';
import { primaryChord } from './support/chord';
import { installClipboardShim } from './support/clipboard';
import { connectAndExpand } from './support/connect';
import { newConnectionControl, postgresCreateArgs } from './support/connectionArgs';
import {
  cellNavButton,
  gridCell,
  gridRow,
  gridScroller,
  gutterCell,
  headerCell,
  rightViewport,
} from './support/grid';
import {
  expectActiveCellClearsGutter,
  expectWheelOverGutterScrolls,
} from './support/gutterScenarios';
import {
  BIG_ROWS_PATH,
  bigRowsFixture,
  bigRowsHugePage,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { CONTROL, connectAndOpenSpikeGrid, PORT, ROW_COUNT } from './support/spikeGrid';
import { findRow, openRowMenu, settleFrames } from './support/tree';

// A sideways drag from the middle of `box`, as a header's resize handle takes it.
async function dragFrom(
  page: UiPage,
  box: { x: number; y: number; width: number; height: number },
  by: number,
): Promise<void> {
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + by, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
}

const fitsItsBox = async (el: UiLocator) => {
  const { width, clientWidth } = await scroll(el).read();
  return width <= clientWidth + 1;
};

// With a 10 000-match search active, selection change still lands inside the 150ms gate.
/** The 10 000 row page of `big_rows`. */
async function openTallGrid(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
): Promise<import('@workbench/testing/ui/driver/api').UiPage> {
  const BIG_CONNECTION_ID = 'conn-slick-search-big';
  const BIG_CONNECTION_SUMMARY = postgresConnectionSummary(
    BIG_CONNECTION_ID,
    'Search Big DB',
    'cyan',
  );
  const bigControl: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Search Big DB'), BIG_CONNECTION_SUMMARY),
    ...bigRowsFixture(BIG_CONNECTION_ID).control,
  ];
  const bigPort: PortSnapshot[] = [
    ...bigRowsFixture(BIG_CONNECTION_ID).port, // pageSize=100 — the tab's own initial load
    bigRowsHugePage(BIG_CONNECTION_ID), // pageSize=10000 — page-size-10000's own request
  ];

  const { window: page } = await relaunch({ control: bigControl, stream: bigPort });
  await connectAndExpand(page, 'Search Big DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);
  await page.click('[data-testid="page-size-10000"]');
  await expect
    .poll(async () => page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`).count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);
  return page;
}

/** A 10 000 row page with one search match per row. */
async function openTenThousandMatches(
  relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch'],
): Promise<import('@workbench/testing/ui/driver/api').UiPage> {
  const page = await openTallGrid(relaunch);

  // 10 000 matches, one per row: big_rows `id` is a bare digit string, so a digit-run regex matches
  // `id` once per row, never `hash`.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^\\d+$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 10,000', {
    timeout: 15_000,
  });
  return page;
}

test('select-all works with 10 000 search matches, counted with digit grouping', {
  tag: '@timed',
}, async ({ relaunch }) => {
  test.setTimeout(60_000);
  const page = await openTenThousandMatches(relaunch);
  await selectAllWithin(page, 150);
});

async function selectAllWithin(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  budgetMs: number,
): Promise<void> {
  await resetFreezeProbe(page);
  await page.click('[data-testid="grid-select-all"]');
  await expectResponsive(page, 'select-all', budgetMs);
  await expect(page.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);
}

test('select-all completes within 150 ms, wide and tall', { tag: '@timed' }, async ({
  relaunch,
}) => {
  test.setTimeout(60_000);
  const { window: wide } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(wide);
  await selectAllWithin(wide, 150);
  await selectAllWithin(await openTallGrid(relaunch), 150);
});

// Regression: onSelectAll used the page row count as upper bound, not the filtered display-row
// count.
test('P22 Pass B follow-up — select-all under an active row filter copies only the visible rows', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-select-all-filter';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Select All Filter DB',
    'magenta',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Select All Filter DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await installClipboardShim(page);

  await connectAndExpand(page, 'Select All Filter DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^[1-3]$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 3');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3);

  // Click a cell first: SlickGrid's keydown listener is bound to its focus sink, and select-all
  // leaves nothing focused.
  await gridCell(page, 1, 'id').click();
  const corner = page.locator('[data-testid="grid-select-all"]');
  await corner.click();
  await expect(page.locator(`${part('grid-select-all-active')}`)).toHaveCount(1);

  // Ctrl+C binds to the focus sink only: refocus it directly, since another cell click collapses
  // the selection.
  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(await primaryChord(page, 'c'));
  const tsv = await clipboard.read(page);
  const lines = tsv.split('\n');
  expect(lines).toHaveLength(3); // not the page row count (~100)
  expect(lines).toEqual([
    '1\tc4ca4238a0b923820dcc509a6f75849b',
    '2\tc81e728d9d4c2f636f067f89cc14862c',
    '3\teccbc87e4b5ce2fe28308fd9f2a7baf3',
  ]);
});

// The inserts.length watcher rendered the touched range but never scrolled to it, so a staged
// insert was invisible.
test('P22b D17 — a staged insert row scrolls into view, and a discard does not scroll', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  await scroll(viewport).to({ top: 0 });
  await settleFrames(page);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(0);

  await page.click('[data-testid="toolbar-add-row"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(1);
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(0);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toBeVisible();

  await scroll(viewport).to({ top: 0 });
  await settleFrames(page);
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(0);
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.top),
  ).resolves.toBe(0);
});

test('P182 — keyboard navigation past the right edge keeps the active cell clear of the pinned gutter and the edge', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectActiveCellClearsGutter(page);
});

test('P182 — a gutter click or right-click while scrolled right selects the row without scrolling back', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await expect(gutterCell(page, 3)).toBeVisible();
  await scroll(viewport).to({ left: 300 });
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="col5"]')).toBeVisible();

  await gutterCell(page, 3).click();
  await expect(gridCell(page, 3, 'col5')).toHaveAttribute('data-selected', 'true', {
    timeout: 5_000,
  });
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.left),
  ).resolves.toBe(300);

  await gutterCell(page, 5).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await expect(
    scroll(viewport)
      .read()
      .then((s) => s.left),
  ).resolves.toBe(300);
});

test('P182 — the wheel over the gutter scrolls the grid', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectWheelOverGutterScrolls(page);
});
test('P22 Pass B C11 T9 — the nav button is always visible per nav cell, positioned left, absent off a nav column', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-navbtn';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Nav Button DB', 'grey');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Nav Button DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Nav Button DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="product_id"]'),
  ).toBeVisible();

  // Nav button is always visible on nav-eligible cells, never hover-gated, and overlays the cell
  // text.

  await expect(cellNavButton(page, 0, 'product_id')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'order_id')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'quantity')).toHaveCount(0);
  const quantityButtons = gridCell(page, 0, 'quantity').locator('[data-testid="cell-nav-button"]');
  await expect(quantityButtons).toHaveCount(0);

  await expect(cellNavButton(page, 0, 'product_id')).toHaveAttribute('data-nav-kind', 'fk');
  const cellBox = await gridCell(page, 0, 'product_id').boundingBox();
  const btnBox = await cellNavButton(page, 0, 'product_id').boundingBox();
  if (!cellBox || !btnBox) throw new Error('missing bounding box');
  expect(btnBox.x - cellBox.x).toBeGreaterThanOrEqual(0);
  expect(btnBox.x - cellBox.x).toBeLessThanOrEqual(24);

  await expect(cellNavButton(page, 0, 'order_id')).toHaveAttribute('data-nav-kind', 'fk');
  const bothPresent = await Promise.all([
    cellNavButton(page, 0, 'product_id').isVisible(),
    cellNavButton(page, 0, 'order_id').isVisible(),
  ]);
  expect(bothPresent).toEqual([true, true]);
});

test('P22 postscript — PK/FK header badge and select-zone survive a tab switch, not just a fresh open', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-switchback';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Switchback DB', 'cyan');
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Switchback DB'), CONNECTION_SUMMARY),
    ...orderItemsFixture(CONNECTION_ID).control,
  ];
  const { window: page } = await relaunch({
    control,
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Switchback DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  const firstTabId = (await page
    .locator('[data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id')) as string;
  const productHeader = page.locator('[data-testid="grid-header-cell"][data-column="product_id"]');
  await expect(productHeader).toBeVisible();
  await expect(productHeader.locator(`${part('grid-header-key-fk')}`)).toHaveCount(1);
  await expect(productHeader.locator('[data-testid="grid-header-select"]')).toHaveCount(1);

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-data-new-tab"]');
  await expect(
    page.locator('[data-testid="grid-header-cell"][data-column="product_id"]'),
  ).toBeVisible();
  const secondTabId = (await page
    .locator('[data-testid="tab"][data-active="true"]')
    .getAttribute('data-tab-id')) as string;
  expect(secondTabId).not.toBe(firstTabId);

  await page.locator(`[data-testid="tab"][data-tab-id="${firstTabId}"]`).click();
  await expect(productHeader).toBeVisible();
  await expect(productHeader.locator(`${part('grid-header-key-fk')}`)).toHaveCount(1);
  await expect(productHeader.locator('[data-testid="grid-header-select"]')).toHaveCount(1);
  await expect(cellNavButton(page, 0, 'product_id')).toHaveCount(1);
});

test('a column-resize drag keeps the scroll, the selection and the open editor', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  await scroll(viewport).to({ top: 600, left: 300 });
  await settleFrames(page);
  const header = headerCell(page, 'col3');
  await expect(header).toBeVisible();
  const picked = gridCell(page, 30, 'col3');
  await picked.click();
  await expect(picked).toHaveAttribute('data-selected', 'true');
  const value = await picked.innerText();
  const editor = page.locator('[data-testid="cell-editor"]');
  await expect(editor).toContainText(value);
  const before = await scroll(viewport).read();
  const widthBefore = (await header.boundingBox())!.width;

  const box = (await header.locator(part('grid-resize-handle')).boundingBox())!;
  await dragFrom(page, box, 60);

  await expect
    .poll(async () => (await header.boundingBox())!.width)
    .toBeGreaterThan(widthBefore + 30);
  const after = await scroll(viewport).read();
  expect([after.left, after.top]).toEqual([before.left, before.top]);
  await expect(picked).toHaveAttribute('data-selected', 'true');
  await expect(picked).toHaveText(value);
  await expect(editor).toContainText(value);
});

test('a column min width fits its header, and no edge scrolls past its end', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-header-floor';
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        postgresCreateArgs('Header Floor DB'),
        postgresConnectionSummary(CONNECTION_ID, 'Header Floor DB', 'amber'),
      ),
      ...orderItemsFixture(CONNECTION_ID).control,
    ],
    stream: orderItemsFixture(CONNECTION_ID).port,
  });
  await connectAndExpand(page, 'Header Floor DB');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();

  const header = headerCell(page, 'product_id');
  await expect(header).toContainText('FK');
  const nameEl = header.locator(part('grid-column-name'));
  const notEllipsised = () => fitsItsBox(nameEl);
  await expect.poll(notEllipsised).toBe(true);
  const width = async () => (await header.boundingBox())!.width;
  const dragHandle = async (by: number) => {
    const box = (await header.locator(part('grid-resize-handle')).boundingBox())!;
    await dragFrom(page, box, by);
  };
  const first = await width();
  await dragHandle(100);
  await expect.poll(width).toBeGreaterThan(first + 50);
  await dragHandle(-500);
  await expect.poll(width).toBeLessThanOrEqual(first);
  await expect.poll(notEllipsised).toBe(true);

  // A table that fits has nowhere to go.
  const fitting = await scroll(gridScroller(page)).read();
  expect(fitting.height - fitting.clientHeight).toBeLessThanOrEqual(0);
  const fittingBox = (await gridScroller(page).boundingBox())!;
  await page.mouse.move(fittingBox.x + fittingBox.width / 2, fittingBox.y + fittingBox.height / 2);
  await page.mouse.wheel(0, 400);
  await page.mouse.wheel(0, -400);
  expect((await scroll(gridScroller(page)).read()).top).toBe(0);

  const { window: wide } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(wide);
  const viewport = rightViewport(wide);
  const at = (await viewport.boundingBox())!;
  await wide.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  const offsets = async () => {
    const { left, top } = await scroll(viewport).read();
    return [left, top];
  };
  await wide.mouse.wheel(0, -400);
  await wide.mouse.wheel(-400, 0);
  await expect.poll(offsets).toEqual([0, 0]);
  await wide.mouse.wheel(10_000_000, 0);
  await wide.mouse.wheel(0, 10_000_000);
  const end = await offsets();
  expect(end[0]).toBeGreaterThan(1000);
  expect(end[1]).toBeGreaterThan(1000);
  await wide.mouse.wheel(400, 0);
  await wide.mouse.wheel(0, 400);
  await expect.poll(offsets).toEqual(end);
});

test('a mostly vertical trackpad gesture never moves the grid sideways', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  const at = (await viewport.boundingBox())!;
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  for (let i = 0; i < 6; i++) await page.mouse.wheel(15, 60);
  await expect.poll(async () => (await scroll(viewport).read()).top).toBeGreaterThan(0);
  expect((await scroll(viewport).read()).left).toBe(0);
  await page.mouse.wheel(300, 0);
  await expect.poll(async () => (await scroll(viewport).read()).left).toBeGreaterThan(0);
});

test('P195 — a reload with very different data keeps the settled column widths', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-settled-widths';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Settled Widths DB', 'cyan');
  const fixture = orderItemsFixture(CONNECTION_ID);
  // The 1k page has same-column rows ~100x wider than the opening 100-row page.
  const wide = fixture.port.find(
    (snap) => (snap.payload as { pageSize: number }).pageSize === 1000,
  );
  if (!wide) throw new Error('fixture has no 1000-row read');
  const widePage = (wide.response as { page: { rows: (string | null)[][] } }).page;
  widePage.rows = widePage.rows.map((r) => r.map((v) => `${v}-${'w'.repeat(120)}`));
  const control: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Settled Widths DB'), CONNECTION_SUMMARY),
    ...fixture.control,
  ];
  const { window: page } = await relaunch({ control, stream: fixture.port });
  await connectAndExpand(page, 'Settled Widths DB');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();

  const header = page.locator('[data-testid="grid-header-cell"][data-column="product_id"]');
  // Table metadata arrives after the first rows and rebuilds the headers with their key badges; a
  // width read before that comes from the replaced node.
  await expect(header).toContainText('FK');
  const widthBefore = await header.boundingBox().then((b) => b?.width ?? Number.NaN);

  await page.click('[data-testid="page-size-1000"]');
  await expect(page.locator('[data-testid="data-grid"]')).toContainText('www');
  const widthAfter = await header.boundingBox().then((b) => b?.width ?? Number.NaN);

  expect(widthAfter).toBe(widthBefore);
});

test('P22 Pass B follow-up — the cell selection highlight tracks its row through a filter change, and Delete still targets it (finding 1)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-select-highlight-filter';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Select Highlight Filter DB',
    'blue',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Select Highlight Filter DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  // Deletes rows; a plain Delete on cells sets NULL.
  const DELETE_KEY = 'Meta+Backspace';

  await connectAndExpand(page, 'Select Highlight Filter DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  await gridCell(page, 1, 'id').click();
  await expect(gridCell(page, 1, 'id')).toHaveAttribute('data-selected', 'true');

  // Filter to ids 2/4: id=4 renders at display position 1, where a stale position-keyed highlight
  // would point.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^[24]$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 2');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(2);

  await expect(gridCell(page, 1, 'id')).toHaveAttribute('data-selected', 'true');
  await expect(gridCell(page, 3, 'id')).not.toHaveAttribute('data-selected', 'true');

  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(DELETE_KEY);
  await expect(gridRow(page, 1)).toHaveAttribute('data-pending', 'deleted');
  await expect(gridRow(page, 3)).not.toHaveAttribute('data-pending', 'deleted');
});

test('P22 Pass B follow-up — a range selection under an active filter only copies/deletes the visible rows in its span (finding 3)', async ({
  relaunch,
}) => {
  const CONNECTION_ID = 'conn-slick-range-filter-span';
  const CONNECTION_SUMMARY = postgresConnectionSummary(
    CONNECTION_ID,
    'Range Filter Span DB',
    'grey',
  );
  const FIXTURE = bigRowsFixture(CONNECTION_ID);

  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(postgresCreateArgs('Range Filter Span DB'), CONNECTION_SUMMARY),
    ...FIXTURE.control,
  ];

  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await installClipboardShim(page);
  // Deletes rows; a plain Delete on cells sets NULL.
  const DELETE_KEY = 'Meta+Backspace';

  await connectAndExpand(page, 'Range Filter Span DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator(`[data-testid="data-grid"] ${part('grid-cell')}`)).not.toHaveCount(0);

  // Filter to ids 1/2/3/90: a contiguous run plus a far outlier, so a shift-click spans 86 hidden
  // page rows.
  await page.click('[data-testid="toolbar-search"]');
  await expect(page.locator('[data-testid="search-bar"]')).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^([1-3]|90)$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('of 4');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(4);

  // Shift-click id=1 to id=90: `range` selection spans every filtered-out row between.
  await gridCell(page, 0, 'id').click();
  await gridCell(page, 89, 'id').click({ modifiers: ['Shift'] });
  await expect.poll(() => page.locator(part('grid-cell-selected')).count()).toBeGreaterThan(0);

  await page
    .locator(`${part('grid-focus')}`)
    .first()
    .focus();
  await page.keyboard.press(await primaryChord(page, 'c'));
  const tsv = await clipboard.read(page);
  expect(tsv.split('\n')).toEqual(['1', '2', '3', '90']);

  await page.keyboard.press(DELETE_KEY);
  for (const row of [0, 1, 2, 89]) {
    await expect(gridRow(page, row)).toHaveAttribute('data-pending', 'deleted');
  }
  await expect(page.locator('[data-testid="pending-count-chip"]')).toHaveText('4 rows pending');
});

// slickgrid 6 renders horizontally only after 0.8 viewport widths; KiraSlickGrid from 20 px
// (overscan clamped to OVERSCAN_PX).
test('P801 — a horizontal scroll past the column overscan leaves no visible header column without body cells', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  for (const step of [600, 600, 600]) {
    const { left } = await scroll(viewport).read();
    await scroll(viewport).to({ left: left + step });
    await settleFrames(page);
    await settleFrames(page);
    const vp = await viewport.boundingBox();
    if (!vp) throw new Error('grid viewport has no bounding box');
    const row = viewport.locator('[data-testid="grid-row"]').first();
    const missing: string[] = [];
    for (const header of await viewport.locator('[data-testid="grid-header-cell"]').all()) {
      const box = await header.boundingBox();
      if (!box) throw new Error('header cell has no bounding box');
      if (box.x + box.width <= vp.x || box.x >= vp.x + vp.width) continue;
      const column = (await header.getAttribute('data-column')) ?? '';
      const cell = row.locator(`[data-testid="grid-cell"][data-column="${column}"]`);
      if ((await cell.count()) === 0) missing.push(column);
    }
    expect(missing).toEqual([]);
  }
  expect(
    await scroll(viewport)
      .read()
      .then((s) => s.left),
  ).toBeGreaterThan(1000);
});

test('P182 — the last row is reachable by keyboard and by native scroll, and a short table does not scroll', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);

  await gridCell(page, 0, 'id').click();
  await page.keyboard.press('Control+End');
  const lastRow = gridRow(page, ROW_COUNT - 1);
  await expect(lastRow).toBeVisible();
  const vpBox = await viewport.boundingBox();
  if (!vpBox) throw new Error('grid viewport has no bounding box');
  const band = { bottom: vpBox.y + (await scroll(viewport).read()).clientHeight };
  const rowBox = await lastRow.boundingBox();
  if (!rowBox) throw new Error('last row has no bounding box');
  expect(rowBox.y + rowBox.height).toBeLessThanOrEqual(band.bottom + 1);

  const { height } = await scroll(viewport).read();
  await scroll(viewport).to({ top: height });
  await settle(page, 'two frames pass before the scroll position is read back');
  const state = await scroll(viewport).read();
  const end = { scrollTop: state.top, max: state.height - state.clientHeight };
  expect(Math.abs(end.scrollTop - end.max)).toBeLessThanOrEqual(1);
});

test('rows fill the viewport right after each fast vertical scroll, gutter pinned', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  const viewport = rightViewport(page);
  const rows = page.locator('[data-testid="data-grid"] [data-testid="grid-row"]');
  await expect(gutterCell(page, 0)).toBeVisible();
  const box = await viewport.boundingBox();
  const header = await headerCell(page, 'id').boundingBox();
  if (!box || !header) throw new Error('grid has no bounding box');
  const band = {
    top: header.y + header.height,
    bottom: box.y + (await scroll(viewport).read()).clientHeight,
  };

  // No waiting between a scroll and its read: a frame that lags shows as a gap.
  for (const step of [600, 2000]) {
    for (let i = 1; i <= 8; i++) {
      await scroll(viewport).to({ top: i * step });
      const boxes = [];
      for (let r = 0; r < (await rows.count()); r++) {
        const row = await rows.nth(r).boundingBox();
        if (row) boxes.push(row);
      }
      expect(Math.min(...boxes.map((b) => b.y))).toBeLessThanOrEqual(band.top + 1);
      expect(Math.max(...boxes.map((b) => b.y + b.height))).toBeGreaterThanOrEqual(band.bottom - 1);
    }
  }

  await scroll(viewport).to({ top: 2000, left: 300 });
  const gutter = await page.locator('[data-testid="grid-gutter-cell"]').first().boundingBox();
  expect(Math.abs((gutter?.x ?? Number.NaN) - box.x)).toBeLessThanOrEqual(1);
});
