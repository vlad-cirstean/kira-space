import { DATA_OP } from '@shared/protocol/dataOps';
import { expect } from '@workbench/testing/ui/driver/expect';
import { clipboard } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { primaryChord } from './support/chord';
import { installClipboardShim } from './support/clipboard';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { cellText, gridCell } from './support/grid';
import {
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

// J-GRID-013 / J-GRID-035, UI half of dbflow TestGridPasteNullAndEmpty: a pasted TSV ending in an
// empty field sends NULL, never ''.

const CONNECTION_ID = 'conn-grid-paste';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const SENT = contract<{ ops: unknown[] }>('studio-grid-paste', 'mutate:ops');

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Paste DB'),
    postgresConnectionSummary(CONNECTION_ID, 'Paste DB', 'green'),
  ),
  ...FIXTURE.control,
];

const PORT: PortSnapshot[] = [
  ...FIXTURE.port,
  {
    op: DATA_OP.mutate,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, ops: SENT.ops },
    response: { kind: 'mutate', affectedRows: 2 },
  },
  {
    op: DATA_OP.invalidate,
    payload: { connectionId: CONNECTION_ID, path: COMPOSITE_PK_PATH, scope: 'pages' },
    response: { kind: 'invalidate' },
  },
];

test('pasting an empty last field stages NULL and sends the contract ops', async ({ relaunch }) => {
  test.setTimeout(180_000);
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });
  await installClipboardShim(page);
  await connectAndExpand(page, 'Paste DB');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  expect(COMPOSITE_PK_COLUMNS.find((c) => c.name === 'name')?.nullable).toBe(true);

  await clipboard.write(page, '2\t1\t\n3\t3\t');
  await gridCell(page, 2, 'tenant_id').click();
  await grid.focus();
  await page.keyboard.press(await primaryChord(page, 'v'));
  await expect(gridCell(page, 2, 'name')).toHaveClass(/pending-edit/);
  expect(await cellText(page, 2, 'name')).toBe('NULL');
  const insertInputs = page
    .locator('[data-testid="grid-row-insert"]')
    .locator('[data-testid="grid-cell-insert"] input');
  await expect(insertInputs.nth(0)).toHaveValue('3');
  await expect(insertInputs.nth(2)).toHaveValue('');

  await page.click('[data-testid="toolbar-commit-changes"]');
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.mutate).length)
    .toBe(1);
  const sent = (await stream.ops()).filter((o) => o.op === DATA_OP.mutate);
  expect((sent[0].payload as { ops: unknown[] }).ops).toEqual(SENT.ops);
});
