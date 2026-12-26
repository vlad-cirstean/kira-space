import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { gridCell, gutterCell, headerCell } from './support/grid';
import {
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

// J-GRID-021: a staged edit is keyed by primary key, so sort and Refresh move it with its row;
// reverts clear their scope.

const CONNECTION_ID = 'conn-grid-survive';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Survive DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'Survive DB', 'green'),
  ),
  ...FIXTURE.control,
];

const POSITION = {
  offset: 0,
  pageSize: 100,
  hasMore: false,
  nextToken: null,
  prevToken: null,
  strategy: 'keyset' as const,
};
const SORTED = { kind: 'structured', terms: [{ column: 'entity_id', direction: 'desc' }] };
const SORTED_ROWS = [
  ['1', '2', 'tenant 1 / entity 2'],
  ['1', '1', 'tenant 1 / entity 1'],
  ['2', '1', 'tenant 2 / entity 1'],
];
const sortedRead: PortSnapshot = {
  op: DATA_OP.read,
  payload: {
    connectionId: CONNECTION_ID,
    path: COMPOSITE_PK_PATH,
    projection: null,
    filter: null,
    sort: SORTED,
    pageSize: 100,
    cursor: { mode: 'offset', offset: 0 },
  },
  response: {
    kind: 'read',
    page: {
      kind: 'tabular',
      columns: COMPOSITE_PK_COLUMNS,
      rows: SORTED_ROWS,
      position: POSITION,
      truncatedCells: 0,
    },
    source: 'server',
  },
};

test('staged edits follow their row through sort and refresh, and revert by scope', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: [
      ...FIXTURE.port,
      sortedRead,
      {
        op: DATA_OP.invalidate,
        payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH },
        response: { kind: 'invalidate' },
      },
      sortedRead,
    ],
  });
  await connectAndExpand(page, 'Survive DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 1');

  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('edited');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');

  await headerCell(page, 'entity_id').click({ button: 'right' });
  await page.click('[data-testid="menu-item-sort-desc"]');
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 2');
  await expect(gridCell(page, 0, 'name')).not.toHaveAttribute('data-pending', 'true');
  await expect(gridCell(page, 1, 'name')).toHaveText('edited');
  await expect(gridCell(page, 1, 'name')).toHaveAttribute('data-pending', 'true');

  await page.click('[data-testid="toolbar-refresh"]');
  await expect(gridCell(page, 1, 'name')).toHaveAttribute('data-pending', 'true');
  await expect(gridCell(page, 1, 'name')).toHaveText('edited');

  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('tenant 1 / entity 1');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
  await expect(gridCell(page, 1, 'name')).toHaveText('tenant 1 / entity 1');

  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('again');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 1, 'name')).toHaveAttribute('data-pending', 'true');
  await gutterCell(page, 1).click({ button: 'right' });
  await page.click('[data-testid="menu-item-revert-row"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);

  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('third');
  await page.keyboard.press('Enter');
  await gutterCell(page, 2).click();
  await page.click('[data-testid="toolbar-delete-row"]');
  await expect(page.locator('[data-testid="toolbar-discard-changes"]')).toBeVisible();
  await page.click('[data-testid="toolbar-discard-changes"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
  await expect(gridCell(page, 1, 'name')).not.toHaveAttribute('data-pending', 'true');
});

test('a failed next page puts the page number back and keeps staged edits', async ({
  relaunch,
}) => {
  const read = FIXTURE.port[0];
  const first: PortSnapshot = {
    ...read,
    response: {
      kind: 'read',
      page: {
        kind: 'tabular',
        columns: COMPOSITE_PK_COLUMNS,
        rows: SORTED_ROWS,
        position: { ...POSITION, hasMore: true, strategy: 'offset' },
        truncatedCells: 0,
      },
      source: 'server',
    },
  };
  const second: PortSnapshot = {
    ...read,
    payload: { ...(read.payload as object), cursor: { mode: 'offset', offset: 100 } },
    response: undefined,
    error: { code: 'E_QUERY', message: 'read timed out' },
  };
  const { window: page } = await relaunch({ control: CONTROL, stream: [first, second] });
  await connectAndExpand(page, 'Survive DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('edited');
  await page.keyboard.press('Enter');

  await page.click('[data-testid="pager-next"]');
  await expect(page.locator('[data-testid="error-strip"]')).toContainText('read timed out');
  await expect(page.locator('[data-testid="pager-page-input"]')).toHaveValue('1');
  await expect(gridCell(page, 0, 'name')).toHaveText('edited');
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');
});
