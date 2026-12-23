import { DATA_OP } from '@shared/protocol/dataOps';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { settle } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { readSnapshot } from './support/engineFixture';
import { gridCell } from './support/grid';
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

test('an inline edit open at Commit is part of the commit', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: portFor([FIRST_UPDATE, SECOND_UPDATE], 'open edit'),
  });
  await openGrid(page);

  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('committed value');
  await page.keyboard.press('Enter');
  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('open edit');
  await page.click('[data-testid="toolbar-commit-changes"]');

  await expect(gridCell(page, 1, 'name')).toHaveText('open edit', { timeout: 15_000 });
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0, {
    timeout: 15_000,
  });
});

test('a dock edit made while a commit is in flight is refused, not staged then dropped', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: portFor([FIRST_UPDATE], 'tenant 1 / entity 2'),
  });
  await openGrid(page);

  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('committed value');
  await page.keyboard.press('Enter');
  await expect(gridCell(page, 0, 'name')).toHaveClass(/pending-edit/);

  // The dock publishes its stage closure before the commit starts; a programmatic click keeps the
  // dock focused.
  await gridCell(page, 1, 'name').click();
  const panel = page.locator('[data-testid="cell-editor-panel"]');
  await panel.waitFor();
  await panel.locator(part('editor-lines')).click();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('typed mid-flight');
  await page.evaluate(() =>
    (document.querySelector('[data-testid="toolbar-commit-changes"]') as HTMLButtonElement).click(),
  );
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  await page.keyboard.press('ControlOrMeta+Enter');

  await settle(page, 'REASON?', 300);
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  expect(await gridCell(page, 1, 'name').getAttribute('class')).not.toMatch(/pending-edit/);
  await expect(gridCell(page, 0, 'name')).toHaveText('committed value', { timeout: 15_000 });
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0, {
    timeout: 15_000,
  });
});
