import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { domClick, expect, part, type Relaunch, settle, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { pressMenuKey } from '../support/mockRuntime';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { commitSnapshots, readSnapshot } from './support/engineFixture';
import { gridCell, gutterCell, insertRow } from './support/grid';
import {
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

// Edits made while a commit is in flight were staged then dropped by clearPending; an inline editor
// open at Commit staged late.

const CONNECTION_ID = 'conn-commit-in-flight';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('In-flight DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'In-flight DB', 'green'),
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
const FIRST_UPDATE = {
  kind: 'update',
  key: { tenant_id: '1', entity_id: '1' },
  changes: { name: 'committed value' },
  expect: { name: 'tenant 1 / entity 1' },
} as const;
const SECOND_UPDATE = {
  kind: 'update',
  key: { tenant_id: '1', entity_id: '2' },
  changes: { name: 'open edit' },
  expect: { name: 'tenant 1 / entity 2' },
} as const;

function portFor(ops: readonly unknown[], secondName: string): PortSnapshot[] {
  return [
    ...FIXTURE.port,
    {
      op: DATA_OP.mutate,
      payload: {
        connectionId: CONNECTION_ID,
        path: COMPOSITE_PK_PATH,
        ops,
      },
      response: { kind: 'mutate', affectedRows: 1 },
      delayMs: 3000,
    },
    {
      op: DATA_OP.invalidate,
      payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, scope: 'pages' },
      response: { kind: 'invalidate' },
    },
    readSnapshot(CONNECTION_ID, COMPOSITE_PK_PATH, {
      kind: 'tabular',
      columns: COMPOSITE_PK_COLUMNS,
      rows: [
        ['1', '1', 'committed value'],
        ['1', '2', secondName],
        ['2', '1', 'tenant 2 / entity 1'],
      ],
      position: POSITION,
      truncatedCells: 0,
    }),
  ];
}

async function openGrid(page: import('@workbench/testing/ui/driver/api').UiPage): Promise<void> {
  await connectAndExpand(page, 'In-flight DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(gridCell(page, 0, 'name')).toBeVisible();
}

/** The grid on `stream`, with the first row's name edited and staged. */
async function openStaged(relaunch: Relaunch, stream: PortSnapshot[]) {
  const started = await relaunch({ control: CONTROL, stream });
  const page = started.window;
  await openGrid(page);
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('committed value');
  await page.keyboard.press('Enter');
  return started;
}

test('an inline edit open at Commit is part of the commit', async ({ relaunch }) => {
  const stream = portFor([FIRST_UPDATE, SECOND_UPDATE], 'open edit');
  const { window: page } = await openStaged(relaunch, stream);
  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('open edit');
  await page.click('[data-testid="toolbar-commit-changes"]');

  await expect(gridCell(page, 1, 'name')).toHaveText('open edit', { timeout: 15_000 });
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0, {
    timeout: 15_000,
  });
});

test('a row duplicated while a commit is in flight is refused, not staged then dropped', async ({
  relaunch,
}) => {
  const stream = portFor([FIRST_UPDATE], 'tenant 1 / entity 2');
  const { window: page } = await openStaged(relaunch, stream);
  await page.click('[data-testid="toolbar-commit-changes"]');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();

  await gutterCell(page, 1).click();
  await page.keyboard.press('ControlOrMeta+d');
  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeDisabled();
  await settle(page, 'nothing may happen: no new row may appear while the commit is out', 300);
  await expect(insertRow(page)).toHaveCount(0, { timeout: 500 });
});

test('a page read started over the commit reload still ends the commit', async ({ relaunch }) => {
  const port = portFor([FIRST_UPDATE], 'tenant 1 / entity 2');
  const reload = port[port.length - 1];
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: [
      ...port.slice(0, -1),
      { ...reload, delayMs: 2000 },
      // Refresh drops pages and count, unlike the commit's own pages-only invalidate.
      {
        op: DATA_OP.invalidate,
        payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH },
        response: { kind: 'invalidate' },
      },
    ],
  });
  await openGrid(page);
  const reads = async () => (await stream.ops()).filter((o) => o.op === DATA_OP.read).length;

  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('committed value');
  await page.keyboard.press('Enter');
  await page.click('[data-testid="toolbar-commit-changes"]');
  // The reload after the commit is on the wire: F5 reads over it.
  await expect.poll(reads, { timeout: 15_000 }).toBe(2);
  await gridCell(page, 2, 'name').click();
  await pressMenuKey(page, 'F5', IPC.viewRefresh);
  await expect.poll(reads, { timeout: 15_000 }).toBe(3);

  // Add row stays off while a commit is pending.
  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeEnabled({ timeout: 15_000 });
  await gridCell(page, 1, 'name').dblclick();
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(1);
});

test('a dock edit made while a commit is in flight is refused, not staged then dropped', async ({
  relaunch,
}) => {
  const stream = portFor([FIRST_UPDATE], 'tenant 1 / entity 2');
  const { window: page } = await openStaged(relaunch, stream);
  await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');

  // The dock publishes its stage closure before the commit starts; a programmatic click keeps the
  // dock focused.
  await gridCell(page, 1, 'name').click();
  const panel = page.locator('[data-testid="cell-editor-panel"]');
  await panel.waitFor();
  await panel.locator(part('editor-lines')).click();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('typed mid-flight');
  await domClick(page.locator('[data-testid="toolbar-commit-changes"]'));
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  await page.keyboard.press('ControlOrMeta+Enter');

  await settle(
    page,
    'nothing may happen: a second commit would have to start within this window',
    300,
  );
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  await expect(gridCell(page, 1, 'name')).not.toHaveAttribute('data-pending', 'true', {
    timeout: 1,
  });
  await expect(gridCell(page, 0, 'name')).toHaveText('committed value', { timeout: 15_000 });
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0, {
    timeout: 15_000,
  });
});

test('a commit that empties page 2 reads page 1 and ends', async ({ relaunch }) => {
  const at = (offset: number, rows: string[][], hasMore: boolean): PortSnapshot => {
    const snap = readSnapshot(CONNECTION_ID, COMPOSITE_PK_PATH, {
      kind: 'tabular',
      columns: COMPOSITE_PK_COLUMNS,
      rows,
      position: { ...POSITION, offset, hasMore, strategy: 'offset' },
      truncatedCells: 0,
    });
    return {
      ...snap,
      payload: { ...(snap.payload as object), cursor: { mode: 'offset', offset } },
    };
  };
  const first = at(0, [['1', '1', 'tenant 1 / entity 1']], true);
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: [
      first,
      at(100, [['2', '1', 'tenant 2 / entity 1']], false),
      at(100, [], false),
      ...commitSnapshots(CONNECTION_ID, COMPOSITE_PK_PATH, [
        {
          kind: 'delete',
          key: { tenant_id: '2', entity_id: '1' },
          expect: { tenant_id: '2', entity_id: '1', name: 'tenant 2 / entity 1' },
        },
      ]),
    ],
  });
  await openGrid(page);
  await page.click('[data-testid="pager-next"]');
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 2 / entity 1');
  await gutterCell(page, 0).click();
  await page.click('[data-testid="toolbar-delete-row"]');
  await page.click('[data-testid="toolbar-commit-changes"]');

  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 1', { timeout: 15_000 });
  await expect(page.locator('[data-testid="pager-page-input"]')).toHaveValue('1');
  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeEnabled({ timeout: 15_000 });
});
