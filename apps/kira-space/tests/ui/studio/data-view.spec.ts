import { DATA_OP } from '@shared/protocol/dataOps';
import { boxCenter, sortableHover } from '@workbench/testing/ui/drag';
import type { ControlSnapshot, LogicalPage } from '../../ipc/support/types';
import { MD5_ROWS } from '../../support/seeds/md5Rows';
import { expect, part, scroll, studioTest as test, type UiPage } from '../fixtures';
import { dbOp } from '../support/dbOps';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import {
  cellText,
  gridCell,
  gridRow,
  gridScroller,
  gutterCell,
  nullMarker,
  sortIndicators,
} from './support/grid';
import type { StudioPortSnapshot } from './support/mockStream';
import {
  BIG_ROWS_COLUMNS,
  BIG_ROWS_PATH,
  bigRowsFixture,
  bigRowsRows,
  NULLS_AND_UNICODE_PAGE,
  NULLS_META,
  NULLS_PATH,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { assertTooltipShows } from './support/tooltip';
import { findRow, settleFrames } from './support/tree';
import { expectCurrentMatchContrast } from './support/webOnly';

// Real captures of app.big_rows and app.nulls_and_unicode, with cursor backreferences ("after:<i>")
// and a `cancelAfterMs` step racing `adapter:cancel`.

const CONNECTION_ID = 'conn-data-view';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Data View DB', 'green');
const FIXTURE = bigRowsFixture(CONNECTION_ID);

const SAVED_SMALL_IDS = {
  id: 'saved-small-ids',
  connectionId: CONNECTION_ID,
  path: BIG_ROWS_PATH,
  name: 'Small ids',
  pinned: false,
  createdAt: '2026-01-01T00:00:00.000Z',
  usedAt: null,
  kind: 'filter' as const,
  body: { where: 'id <= 5', orderBy: null },
};

const HISTORY_SMALL_IDS = {
  id: 'hist-small-ids',
  connectionId: CONNECTION_ID,
  path: BIG_ROWS_PATH,
  where: 'id <= 5',
  orderBy: null,
  usedAt: '2026-01-01T00:00:00.000Z',
};

const BIG_ROWS_PAGE1_NEXT_TOKEN = 'eyJ2IjoxLCJrIjpbIjEwMCJdLCJmIjoiNzY3Y2NlNDM1NDhmNjc5ZiJ9';

const PAGE_B: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(100, 101),
  position: {
    offset: null,
    pageSize: 100,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjIwMCJdLCJmIjoiNzY3Y2NlNDM1NDhmNjc5ZiJ9',
    prevToken: 'eyJ2IjoxLCJrIjpbIjEwMSJdLCJmIjoiNzY3Y2NlNDM1NDhmNjc5ZiJ9',
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_C: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: MD5_ROWS,
  position: {
    offset: null,
    pageSize: 100,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwMCJdLCJmIjoiNzY3Y2NlNDM1NDhmNjc5ZiJ9',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_D: LogicalPage = {
  kind: 'tabular' as const,
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(1000, 1),
  position: {
    offset: 0,
    pageSize: 1000,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwMDAiXSwiZiI6IjIwMGE4OWM3NGQyMmNmNzAifQ',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_E: LogicalPage = {
  kind: 'tabular' as const,
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10000, 1),
  position: {
    offset: 0,
    pageSize: 10000,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwMDAwIl0sImYiOiI1YWIwNzAyNWZmMWNkZmE1In0',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_F: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 1),
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwIl0sImYiOiIyMmQ0ZmE1Y2YxYjUwMDIzIn0',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const COUNT_ALL = {
  payload: {
    opId: 'capture-count-7',
    tabId: null,
    connectionId: 'test-postgres',
    path: 'database:kira_test/schema:app/table:big_rows',
    filter: null,
    refresh: false,
  },
  value: 1000000,
  exact: true,
  at: 1788113423709,
  stale: false,
  source: 'server',
} as const;
const PAGE_H: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 11),
  position: {
    offset: null,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjIwIl0sImYiOiIyMmQ0ZmE1Y2YxYjUwMDIzIn0',
    prevToken: 'eyJ2IjoxLCJrIjpbIjExIl0sImYiOiIyMmQ0ZmE1Y2YxYjUwMDIzIn0',
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_I: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 11),
  position: {
    offset: 10,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjIwIl0sImYiOiIyMmQ0ZmE1Y2YxYjUwMDIzIn0',
    prevToken: 'eyJ2IjoxLCJrIjpbIjExIl0sImYiOiIyMmQ0ZmE1Y2YxYjUwMDIzIn0',
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_J: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(5, 1),
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const COUNT_SMALL = {
  payload: {
    opId: 'capture-count-11',
    tabId: null,
    connectionId: 'test-postgres',
    path: 'database:kira_test/schema:app/table:big_rows',
    filter: 'id <= 5',
    refresh: false,
  },
  value: 5,
  exact: true,
  at: 1788113423724,
  stale: false,
  source: 'server',
} as const;
const PAGE_L: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 999991),
  position: {
    offset: 999990,
    pageSize: 10,
    hasMore: false,
    nextToken: null,
    prevToken: 'eyJ2IjoxLCJrIjpbIjk5OTk5MSJdLCJmIjoiMjJkNGZhNWNmMWI1MDAyMyJ9',
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_N: LogicalPage = {
  kind: 'tabular',
  columns: [
    {
      name: 'id',
      dataType: 'integer',
      typeClass: 'number',
      nullable: false,
      isPrimaryKey: true,
      generated: false,
    },
  ],
  rows: [['1'], ['2'], ['3'], ['4'], ['5'], ['6'], ['7'], ['8'], ['9'], ['10']],
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwIl0sImYiOiI5OWYwOTc1ODRhYTkyODQxIn0',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_P: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 1),
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjEwIl0sImYiOiIwNzdkY2YxZDc5MWFhZDVkIn0',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_Q: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 999991).reverse(),
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: true,
    nextToken: 'eyJ2IjoxLCJrIjpbIjk5OTk5MSJdLCJmIjoiYmZkNTZiODM0M2Y5ZGRjNyJ9',
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: 0,
};
const PAGE_S: LogicalPage = {
  kind: 'tabular',
  columns: BIG_ROWS_COLUMNS,
  rows: bigRowsRows(10, 1),
  position: {
    offset: 0,
    pageSize: 10,
    hasMore: true,
    nextToken: null,
    prevToken: null,
    strategy: 'offset',
  },
  truncatedCells: 0,
};
const INVALID_FILTER_ERROR = {
  message: 'syntax error at or near "sql"',
  code: 'E_QUERY',
};
const CANCEL_ERROR = {
  message: 'operation was cancelled',
  code: 'E_CANCELLED',
};
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(connectionCreateArgs('Data View DB', 'green'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: NULLS_PATH, refresh: false, tabId: null },
    response: { meta: NULLS_META, source: 'server' },
  },
  // Filter-history/saved-filters: `queries*` is Go/SQLite storage the capture harness does not
  // route, so this is schema-accurate fixture data.
  {
    channel: IPC.queriesList,
    args: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH },
    response: [],
  },
  {
    channel: IPC.queriesList,
    args: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH },
    response: [SAVED_SMALL_IDS],
  },
  {
    channel: IPC.queriesHistoryList,
    args: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH, limit: 20 },
    response: [HISTORY_SMALL_IDS],
  },
  {
    channel: IPC.queriesSave,
    args: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      name: 'Small ids',
      body: { where: 'id <= 5', orderBy: null },
      pinned: false,
    },
    response: SAVED_SMALL_IDS,
  },
];

const PORT: StudioPortSnapshot[] = [
  ...FIXTURE.port, // pageSize 100, offset 0 (capture step 1)
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 100,
      cursor: { mode: 'after', token: BIG_ROWS_PAGE1_NEXT_TOKEN },
    },
    response: { kind: 'read', page: PAGE_B, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 100,
      cursor: { mode: 'before', token: PAGE_B.position.prevToken },
    },
    response: { kind: 'read', page: PAGE_C, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 1000,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_D, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10000,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_E, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_F, source: 'server' },
  },
  {
    op: DATA_OP.count,
    payload: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH, filter: null, refresh: false },
    response: {
      kind: 'count',
      value: COUNT_ALL.value,
      exact: COUNT_ALL.exact,
      stale: COUNT_ALL.stale,
      source: COUNT_ALL.source,
    },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10,
      cursor: { mode: 'after', token: PAGE_F.position.nextToken },
    },
    response: { kind: 'read', page: PAGE_H, source: 'server' },
  },
  // data.invalidate() must be answered, or the async function throws and the reload read never
  // runs.
  {
    op: DATA_OP.invalidate,
    payload: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH },
    response: { kind: 'invalidate' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 10 },
    },
    response: { kind: 'read', page: PAGE_I, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: 'id <= 5',
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_J, source: 'server' },
  },
  {
    op: DATA_OP.count,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      filter: 'id <= 5',
      refresh: false,
    },
    response: {
      kind: 'count',
      value: COUNT_SMALL.value,
      exact: COUNT_SMALL.exact,
      stale: COUNT_SMALL.stale,
      source: COUNT_SMALL.source,
    },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 999990 },
    },
    response: { kind: 'read', page: PAGE_L, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: ['id'],
      filter: null,
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_N, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: { kind: 'structured', terms: [{ column: 'id', direction: 'asc' }] },
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_P, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: { kind: 'structured', terms: [{ column: 'id', direction: 'desc' }] },
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_Q, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: null,
      sort: { kind: 'text', text: 'id ASC' },
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: PAGE_S, source: 'server' },
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: 'not valid sql (((',
      sort: null,
      pageSize: 10,
      cursor: { mode: 'offset', offset: 0 },
    },
    error: INVALID_FILTER_ERROR,
  },
  // Mid-flight cancellation (adapter:cancel raced against this read); `delayMs` gives the test time
  // to click Stop.
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: BIG_ROWS_PATH,
      projection: null,
      filter: '(SELECT pg_sleep(2)) IS NULL OR id > 0',
      sort: null,
      pageSize: 10000,
      cursor: { mode: 'offset', offset: 0 },
    },
    error: CANCEL_ERROR,
    untilCancel: true,
  },
  {
    op: DATA_OP.read,
    payload: {
      connectionId: CONNECTION_ID,
      path: NULLS_PATH,
      projection: null,
      filter: null,
      sort: null,
      pageSize: 100,
      cursor: { mode: 'offset', offset: 0 },
    },
    response: { kind: 'read', page: NULLS_AND_UNICODE_PAGE, source: 'server' },
  },
];

// The grid is virtualized: assert "N rows loaded" by scrolling to each end and reading the gutter,
// not counting DOM nodes.
async function scrollGridToBottom(page: UiPage): Promise<void> {
  const grid = gridScroller(page);
  const { height } = await scroll(grid).read();
  await scroll(grid).to({ top: height });
  await settleFrames(page);
}

async function firstGutterNumber(page: UiPage): Promise<string> {
  const grid = gridScroller(page);
  await scroll(grid).to({ top: 0 });
  // Page row 0, not the first DOM node: SlickGrid recycles row nodes, so under load the first holds
  // a stale row.
  return (await gutterCell(page, 0).innerText()).trim();
}

async function lastGutterNumber(page: UiPage): Promise<string> {
  await scrollGridToBottom(page);
  const rows = page
    .locator(`[data-testid="data-grid"] ${part('grid-row')}[data-row]`)
    .filter({ has: page.locator('[data-testid="grid-gutter-cell"]') });
  let best: { row: number; text: string } | null = null;
  for (const el of await rows.all()) {
    const row = Number(await el.getAttribute('data-row'));
    const text = await el.locator('[data-testid="grid-gutter-cell"]').first().textContent();
    if (!best || row > best.row) best = { row, text: (text ?? '').trim() };
  }
  return best?.text ?? '';
}

// Playwright's clipboard grant is Chromium-only and this tier runs WebKit; a `writeText` spy stands
// in.
async function readOpsCount(
  stream: { ops(): Promise<{ op: string }[]> },
  op: string,
): Promise<number> {
  return (await stream.ops()).filter((o) => o.op === op).length;
}

// `data-row` lives on the row, not the cell: read it from the row that holds the match.
const currentMatchRow = async (page: UiPage) =>
  Number(
    await page
      .locator('[data-testid="grid-row"]')
      .filter({ has: page.locator(part('grid-search-match-current')) })
      .getAttribute('data-row'),
  );

test('data view — pagination, count, projection, sort, filter, search, stop, NULLs', async ({
  relaunch,
  consoleErrors,
}) => {
  test.setTimeout(120_000);
  const { window: page, stream, control } = await relaunch({ control: CONTROL, stream: PORT });
  await installClipboardSpy(page);
  await connectAndExpand(page, 'Data View DB', 'green');

  const bigRowsRowLoc = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRowLoc.dblclick();

  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="id"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-header-cell"][data-column="hash"]')).toBeVisible();
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('1');
  await expect.poll(() => lastGutterNumber(page)).toBe('100');

  const pagerBox = await page.locator('[data-testid="pager"]').boundingBox();
  const pageSizeBox = await page.locator('[data-testid="page-size-picker"]').boundingBox();
  const searchToggleBox = await page.locator('[data-testid="toolbar-search"]').boundingBox();
  if (!pagerBox || !pageSizeBox || !searchToggleBox) {
    throw new Error('pager, page-size-picker or toolbar-search has no bounding box');
  }
  expect(pagerBox.x).toBeLessThan(pageSizeBox.x);
  expect(pagerBox.x).toBeLessThan(searchToggleBox.x);
  await expect(page.locator('[data-testid="pager-next"]')).toBeEnabled();

  const dataBar = await page.locator('[data-testid="data-toolbar"]').boundingBox();
  if (!dataBar) throw new Error('data-toolbar has no bounding box');
  const separators = page.locator('[data-testid="data-toolbar"] [data-testid="toolbar-separator"]');
  expect(await separators.count()).toBeGreaterThanOrEqual(1);
  for (let i = 0; i < (await separators.count()); i++) {
    const box = await separators.nth(i).boundingBox();
    if (!box) throw new Error('separator has no bounding box');
    expect(box.width).toBe(1);
    expect(box.height).toBe(14);
    expect(Math.abs(box.y + box.height / 2 - (dataBar.y + dataBar.height / 2))).toBeLessThanOrEqual(
      0.5,
    );
  }

  const dataToolbarBox = await page.locator('[data-testid="data-toolbar"]').boundingBox();
  const runStateBox = await page.locator('[data-testid="run-state"]').first().boundingBox();
  if (!dataToolbarBox || !runStateBox) {
    throw new Error('data-toolbar or run-state has no bounding box');
  }
  // 16, not 12: RunState carries trailing padding, so the gap measures 14; still tight enough to
  // catch the ~76px reservation.
  expect(
    dataToolbarBox.x + dataToolbarBox.width - (runStateBox.x + runStateBox.width),
  ).toBeLessThanOrEqual(16);
  expect(runStateBox.x).toBeGreaterThan(searchToggleBox.x);

  // LAW-12: the run-state label is the toolbar's right-most item, so its text changing never moves
  // a control left of it.
  const runStateLabel = page.locator('[data-testid="run-state-label"]').first();
  await expect(runStateLabel).toBeVisible();
  const leftEdges = () =>
    Promise.all(
      ['pager', 'page-size-picker', 'toolbar-search'].map(async (id) => {
        const el = page.locator(`[data-testid="${id}"]`).first();
        return (await el.count()) ? ((await el.boundingBox())?.x ?? -1) : -1;
      }),
    );
  const edgesAfterFirstLoad = await leftEdges();
  expect(edgesAfterFirstLoad.every((x) => x >= 0)).toBe(true);
  await page.click('[data-testid="toolbar-refresh"]');
  await expect.poll(leftEdges).toEqual(edgesAfterFirstLoad);

  await page.click('[data-testid="pager-next"]');
  await expect.poll(() => firstGutterNumber(page)).toBe('101');

  await page.click('[data-testid="pager-prev"]');
  await expect.poll(() => firstGutterNumber(page)).toBe('1');

  await page.click('[data-testid="page-size-1000"]');
  await expect.poll(() => lastGutterNumber(page), { timeout: 15_000 }).toBe('1000');

  await page.click('[data-testid="page-size-10000"]');
  await expect.poll(() => lastGutterNumber(page), { timeout: 15_000 }).toBe('10000');

  await page.click('[data-testid="page-size-10"]');
  await expect.poll(() => lastGutterNumber(page), { timeout: 15_000 }).toBe('10');

  const countButton = page.locator('[data-testid="toolbar-count"]');
  const countTip = page.locator('[data-slot="tooltip-content"]').first();
  // click()/fill()/press() leave the pointer on a hovered button, so hover() alone fires no new
  // mouseenter: move away first.
  async function hoverCount(): Promise<void> {
    await page.mouse.move(0, 0);
    await countButton.hover();
  }
  await countButton.click();
  await hoverCount();
  await expect(countTip).toContainText(/1,000,000/, { timeout: 15_000 });
  await expect(page.locator('[data-testid="pager"]')).toContainText('of 100,000');

  await page.click('[data-testid="pager-next"]');
  await hoverCount();
  await expect(countTip).toContainText(/1,000,000/);

  const countsBeforeRefresh = await readOpsCount(stream, DATA_OP.count);
  const readsBeforeRefresh = await readOpsCount(stream, DATA_OP.read);
  await page.click('[data-testid="toolbar-refresh"]');
  // Refresh invalidates the count and refetches the page together: the new read marks it done.
  await expect.poll(() => readOpsCount(stream, DATA_OP.read)).toBeGreaterThan(readsBeforeRefresh);
  await countButton.click();
  await expect.poll(() => readOpsCount(stream, DATA_OP.count)).toBe(countsBeforeRefresh + 1);

  await page.fill('[data-testid="filter-where-input"]', 'id <= 5');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await hoverCount();
  await expect(countTip).toContainText('Count all rows');
  await expect(page.locator('[data-testid="pager-last"]')).toBeDisabled();
  await countButton.click();
  await hoverCount();
  await expect(countTip).toContainText(/(?<!\d)5 rows in total/, { timeout: 15_000 });
  await expect(page.locator('[data-testid="pager-last"]')).toBeEnabled();

  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await hoverCount();
  await expect(countTip).toContainText('Count all rows');
  await countButton.click();
  await hoverCount();
  await expect(countTip).toContainText(/1,000,000/, { timeout: 15_000 });

  // The page input reacts only to a native `change` event; Enter does not fire it, Tab does.
  await page.fill('[data-testid="pager-page-input"]', '100000');
  await page.press('[data-testid="pager-page-input"]', 'Tab');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('999991');
  await expect.poll(() => lastGutterNumber(page)).toBe('1000000');

  await page.fill('[data-testid="pager-page-input"]', '999999999');
  await page.press('[data-testid="pager-page-input"]', 'Tab');
  await expect.poll(() => firstGutterNumber(page), { timeout: 15_000 }).toBe('999991');
  await expect.poll(() => lastGutterNumber(page)).toBe('1000000');
  await expect(page.locator('[data-testid="pager-page-input"]')).toHaveValue('100000');

  await page.fill('[data-testid="pager-page-input"]', '0');
  await page.press('[data-testid="pager-page-input"]', 'Tab');
  await expect(page.locator('[data-testid="pager-page-input"]')).toHaveValue('100000');
  await expect.poll(() => firstGutterNumber(page)).toBe('999991');

  await page.click('[data-testid="pager-first"]');
  await expect.poll(() => firstGutterNumber(page)).toBe('1');

  await page.click('[data-testid="toolbar-columns"]');
  await expect(page.locator('[data-testid="columns-menu"]')).toBeVisible();
  await page.keyboard.press('Escape'); // reka Popover has no backdrop element to click
  await expect(page.locator('[data-testid="toolbar-columns"]')).not.toHaveAttribute(
    'data-indicator',
    'true',
  );

  await page.click('[data-testid="toolbar-columns"]');
  await expect(page.locator('[data-testid="columns-menu"]')).toBeVisible();
  const columnItems = page.locator('[data-testid="columns-menu-item"]');
  await columnItems.nth(1).click(); // uncheck "hash", leaving only "id"
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="grid-header-cell"]')).toHaveCount(1, {
    timeout: 10_000,
  });
  const readsAfterProjection = (await stream.ops()).filter((o) => o.op === DATA_OP.read);
  const lastRead = readsAfterProjection[readsAfterProjection.length - 1] as
    | { payload: { projection: string[] | null } }
    | undefined;
  expect(lastRead?.payload.projection).toEqual(['id']);

  await page.click('[data-testid="toolbar-columns"]');
  await page.locator('[data-testid="columns-select-all"]').click();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="grid-header-cell"]')).toHaveCount(2, {
    timeout: 10_000,
  });

  // Dragging a Columns menu row stages a custom order (indicator dot, kept on reopen); dragging
  // back restores it and clears the dot.
  const columnsDot = page.locator('[data-testid="toolbar-columns"] [data-slot="status-dot"]');
  const menuOrder = async () =>
    Promise.all(
      (await page.locator('[data-testid="columns-menu-row"]').all()).map((el) =>
        el.getAttribute('data-name'),
      ),
    );
  const dragColumnRow = async (from: string, to: string) => {
    await page.click('[data-testid="toolbar-columns"]');
    const src = await page
      .locator(`[data-testid="columns-menu-row"][data-name="${from}"]`)
      .boundingBox();
    const dst = await page
      .locator(`[data-testid="columns-menu-row"][data-name="${to}"]`)
      .boundingBox();
    if (!src || !dst) throw new Error('columns menu row has no box');
    await sortableHover(page, boxCenter(src), {
      x: dst.x + dst.width / 2,
      y: dst.y + dst.height * 0.25,
    });
    await page.mouse.up();
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-testid="columns-menu"]')).toHaveCount(0);
  };
  await expect(columnsDot).toHaveCount(0);
  await dragColumnRow('hash', 'id');
  await expect(columnsDot).toHaveCount(1);
  await page.click('[data-testid="toolbar-columns"]');
  expect(await menuOrder()).toEqual(['hash', 'id']);
  await page.keyboard.press('Escape');
  await dragColumnRow('hash', 'id');
  await expect(columnsDot).toHaveCount(0);

  // Alt+Up and Alt+Down step the focused row, which keeps the focus.
  await page.click('[data-testid="toolbar-columns"]');
  await page
    .locator('[data-testid="columns-menu-row"][data-name="hash"]')
    .locator('[data-testid="columns-menu-item"]')
    .focus();
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(menuOrder).toEqual(['hash', 'id']);
  await page.keyboard.press('Alt+ArrowDown');
  await expect.poll(menuOrder).toEqual(['id', 'hash']);
  await page.keyboard.press('Escape');
  await expect(columnsDot).toHaveCount(0);

  const idSortArrow =
    '[data-testid="grid-header-cell"][data-column="id"] [data-testid="grid-header-sort"]';
  await page.click(idSortArrow);
  await expect
    .poll(() => page.locator('[data-testid="pager"]').getAttribute('data-pagination'))
    .toBe('keyset');
  await page.click(idSortArrow);
  await expect.poll(() => firstGutterNumber(page)).toBe('1');
  await expect.poll(() => cellText(page, 0, 'id')).toBe('1000000');

  await page.click(idSortArrow);
  await expect(sortIndicators(page)).toHaveCount(0);
  await expect.poll(() => cellText(page, 0, 'id')).toBe('1'); // default order is still PK-ascending

  await page.fill('[data-testid="filter-orderby-input"]', 'id ASC');
  await page.press('[data-testid="filter-orderby-input"]', 'Enter');
  await expect.poll(() => cellText(page, 0, 'id')).toBe('1');
  await expect(sortIndicators(page)).toHaveCount(1);
  await page.fill('[data-testid="filter-orderby-input"]', '');
  await page.press('[data-testid="filter-orderby-input"]', 'Enter');

  await page.fill('[data-testid="filter-where-input"]', 'id <= 5');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect.poll(() => lastGutterNumber(page), { timeout: 10_000 }).toBe('5');

  const readsBeforeBadFilter = await readOpsCount(stream, DATA_OP.read);
  await page.fill('[data-testid="filter-where-input"]', 'not valid sql (((');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="error-strip"]')).toBeVisible({ timeout: 10_000 });
  await expect.poll(() => firstGutterNumber(page)).toBe('1');
  await expect.poll(() => readOpsCount(stream, DATA_OP.read)).toBe(readsBeforeBadFilter + 1); // the failed attempt itself

  await page.fill('[data-testid="filter-where-input"]', 'id <= 5');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="error-strip"]')).toHaveCount(0);

  // Opened by keyboard, so the menu has only the button to hang from.
  const historyButton = page.locator('[data-testid="filter-history-button"]');
  await historyButton.focus();
  await historyButton.press('Enter');
  await expect(page.locator('[data-testid="filter-history"]')).toBeVisible();
  await expect
    .poll(async () => {
      const button = await historyButton.boundingBox();
      const menu = await page.locator('[data-testid="filter-history"]').boundingBox();
      if (!button || !menu) return false;
      return (
        menu.y >= button.y + button.height - 1 &&
        menu.x <= button.x + button.width &&
        menu.x + menu.width >= button.x
      );
    })
    .toBe(true);
  await expect(page.locator('[data-testid="history-entry"]').first()).toContainText('id <= 5');
  await page.click('[data-testid="save-current-filter"]');
  await page.fill('[data-testid="text-prompt-input"]', 'Small ids');
  await page.click('[data-testid="text-prompt-ok"]');
  await expect(page.locator('[data-testid="saved-entry"]').first()).toContainText('Small ids');
  await page.keyboard.press('Escape');
  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');

  const opsBeforeSearch = (await stream.ops()).length;
  await page.click('[data-testid="toolbar-search"]');
  const searchToolbar = page.locator('[data-testid="search-bar"]');
  await expect(searchToolbar).toBeVisible();
  await page.fill('[data-testid="search-input"]', '1');
  await expect(page.locator('[data-testid="search-count"]')).not.toContainText('No matches');
  await page.click('[data-testid="search-match-case"]');
  await page.click('[data-testid="search-whole-word"]');
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^1$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 1');
  await page.click('[data-testid="search-next"]');
  await page.click('[data-testid="search-prev"]');
  expect((await stream.ops()).length).toBe(opsBeforeSearch);

  const filterToggle = page.locator('[data-testid="search-filter-rows"]');
  const opsBeforeFilterSequence = (await stream.ops()).length;

  await page.fill('[data-testid="search-input"]', '^(2|5|9)$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 3');
  await filterToggle.click();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3);
  await expect(page.locator('[data-testid="grid-gutter-cell"]')).toHaveText(['2', '5', '9']);
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 3');
  await expect(page.locator('[data-testid="search-scope"]')).toContainText(
    'Showing 3 of 10 loaded rows',
  );
  await assertTooltipShows(page, filterToggle, 'Showing only matching rows');
  await page.mouse.move(4, 4);

  await page.click('[data-testid="search-next"]');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('2 of 3');
  await expect(page.locator(`${part('grid-search-match-current')}`)).toBeVisible();
  await expectCurrentMatchContrast(page);

  await gridCell(page, 1, 'id').click();
  await page.keyboard.press('ArrowDown');
  await expect(
    page.locator(`[data-testid="grid-row"] [data-testid="grid-cell"]${part('grid-cell-selected')}`),
  ).toBeVisible();
  await expect(
    gridRow(page, 4).locator(`[data-testid="grid-cell"]${part('grid-cell-selected')}`),
  ).toHaveCount(1);

  await page.click('[data-testid="grid-header-cell"][data-column="id"]', { button: 'right' });
  await page.click('[data-testid="menu-item-copy-column-values"]');
  expect((await lastClipboardWrite(page)).split('\n')).toEqual(['2', '5', '9']);

  await page.fill('[data-testid="search-input"]', '^nope-matches-nothing-here$');
  await expect(page.locator('[data-testid="grid-no-matching-rows"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(0);
  await page.click('[data-testid="grid-show-all-rows"]');
  await expect(page.locator('[data-testid="grid-no-matching-rows"]')).toHaveCount(0);
  await expect(filterToggle).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(10);

  await page.click('[data-testid="toolbar-add-row"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(1);
  await filterToggle.click(); // query is still the zero-match string from above
  await expect(page.locator('[data-testid="grid-no-matching-rows"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(1);
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="grid-row-insert"]')).toHaveCount(0);
  await filterToggle.click();

  await page.fill('[data-testid="search-input"]', '');
  await filterToggle.click();
  await expect(filterToggle).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(10);

  await page.fill('[data-testid="search-input"]', '^(2|5|9)$');
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(3);
  await page.click('[data-testid="search-close"]');
  await expect(searchToolbar).toHaveCount(0);
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(10);
  await page.click('[data-testid="toolbar-search"]');
  await expect(searchToolbar).toBeVisible();
  await expect(filterToggle).toHaveAttribute('aria-pressed', 'false');

  expect((await stream.ops()).length).toBe(opsBeforeFilterSequence);

  await page.click('[data-testid="search-close"]');
  await expect(searchToolbar).toHaveCount(0);

  await page.click('[data-testid="page-size-10000"]');
  await expect.poll(() => lastGutterNumber(page), { timeout: 15_000 }).toBe('10000');

  await scrollGridToBottom(page);
  await page.click('[data-testid="toolbar-search"]');
  await expect(searchToolbar).toBeVisible();
  await page.click('[data-testid="search-regex"]');
  await page.fill('[data-testid="search-input"]', '^9999$'); // id=9999 — one row, near the bottom

  await expect(page.locator(`${part('grid-search-match')}`)).toBeVisible({ timeout: 2_000 });

  await filterToggle.click();
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 1', {
    timeout: 15_000,
  });
  await expect(page.locator('[data-testid="grid-row"]')).toHaveCount(1); // now filtering applies
  await filterToggle.click();

  // The completed match list stays strictly ascending wherever the priority window sat; three rows
  // spread across the page, next x3.
  await page.fill('[data-testid="search-input"]', '^(100|5000|9000)$');
  await expect(page.locator('[data-testid="search-count"]')).toContainText('1 of 3', {
    timeout: 15_000,
  });
  let lastMatchRow = -1;
  for (let i = 0; i < 3; i++) {
    // `data-row` lives on the `.slick-row`, not the cell: read the row number from the closest row
    // ancestor.
    const row = await currentMatchRow(page);
    expect(row).toBeGreaterThan(lastMatchRow);
    lastMatchRow = row;
    await page.click('[data-testid="search-next"]');
  }

  await page.click('[data-testid="search-close"]');
  await expect(searchToolbar).toHaveCount(0);

  const firstBeforeStop = await firstGutterNumber(page);
  const activeTabId = await page
    .locator('[data-testid="tab"][data-active="true"]')
    .first()
    .getAttribute('data-tab-id');
  if (!activeTabId) throw new Error('expected an active tab id');
  await emitWailsEvent(
    page,
    IPC.opUpdate,
    dbOp({
      id: 'op-synthetic-run-state-colour',
      connectionId: CONNECTION_ID,
      tabId: activeTabId,
      startedAt: new Date().toISOString(),
      durationMs: null,
      kind: 'read',
      status: 'running',
      rows: null,
      command: null,
      error: null,
    }),
  );
  await expect(page.locator('[data-testid="run-state"]').first()).toHaveCSS(
    'color',
    'rgb(105, 161, 232)',
  );
  // Close out the synthetic record so it does not linger as "running": opsStore updates only on the
  // next matching-id push.
  await emitWailsEvent(
    page,
    IPC.opUpdate,
    dbOp({
      id: 'op-synthetic-run-state-colour',
      connectionId: CONNECTION_ID,
      tabId: activeTabId,
      startedAt: new Date().toISOString(),
      durationMs: 1,
      kind: 'read',
      status: 'cancelled',
      rows: null,
      command: null,
      error: null,
    }),
  );
  await page.fill('[data-testid="filter-where-input"]', '(SELECT pg_sleep(2)) IS NULL OR id > 0');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(page.locator('[data-testid="toolbar-stop"]')).toBeEnabled();
  await page.click('[data-testid="toolbar-stop"]');
  // The reply is held until opsCancel arrives, so the recovery below proves Stop sent it for the
  // in-flight op id.
  const inFlightRead = (await stream.ops()).find(
    (o) =>
      o.op === DATA_OP.read &&
      (o.payload as { filter?: string }).filter === '(SELECT pg_sleep(2)) IS NULL OR id > 0',
  );
  expect(inFlightRead?.opId).toBeTruthy();
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.opsCancel)
        .map((e) => e.args),
    )
    .toEqual([{ opId: inFlightRead?.opId }]);
  // applyLoadFailure's cancelled branch clears rt.opId on E_CANCELLED: the flip that re-enables
  // Refresh and disables Stop.
  await expect(page.locator('[data-testid="toolbar-stop"]')).toBeDisabled({ timeout: 10_000 });
  await expect.poll(() => firstGutterNumber(page)).toBe(firstBeforeStop);
  await page.fill('[data-testid="filter-where-input"]', '');
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await page.click('[data-testid="page-size-100"]');
  await expect.poll(() => lastGutterNumber(page), { timeout: 15_000 }).toBe('100');

  await (await findRow(page, NULLS_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  const nullCell = gridCell(page, 0, 'label');
  const emptyCell = gridCell(page, 1, 'label');
  await expect(nullMarker(nullCell)).toHaveCount(1);
  await expect(nullCell).toContainText('NULL');
  await expect(nullMarker(emptyCell)).toHaveCount(0);
  await expect(emptyCell).toHaveText('');

  expect(consoleErrors).toEqual([]);
});
