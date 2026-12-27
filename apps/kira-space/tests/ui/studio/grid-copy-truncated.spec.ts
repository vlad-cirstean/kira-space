import type { UiPage } from '@workbench/testing/ui/driver/api';
import { recordClipboard } from '@workbench/testing/ui/driver/helpers';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { expect, part, type Relaunch, studioTest as test } from '../fixtures';
import {
  NULLS_AND_UNICODE_COLUMNS,
  NULLS_AND_UNICODE_ROWS,
  NULLS_AND_UNICODE_TRUNCATED_CELLS,
  NULLS_AND_UNICODE_TRUNCATED_ROWS,
} from './support/cellEditorCaptures';
import { primaryChord } from './support/chord';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { gridCell } from './support/grid';
import {
  NULLS_PATH,
  nullsAndUnicodeFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { assertTooltipShows, CUT_TIP } from './support/tooltip';
import { findRow } from './support/tree';

// Copying a cell the engine cut at 64 KiB says so, never a plain copy. Go half: dbflow
// TestGridReadFlagsClippedCell.

const CONNECTION_ID = 'conn-copy-truncated';
const FIXTURE = nullsAndUnicodeFixture(CONNECTION_ID);
const PAGE: LogicalPage = {
  kind: 'tabular',
  columns: NULLS_AND_UNICODE_COLUMNS,
  rows: NULLS_AND_UNICODE_ROWS,
  position: {
    offset: 0,
    pageSize: 100,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'keyset',
  },
  truncatedCells: NULLS_AND_UNICODE_TRUNCATED_CELLS,
  truncatedRows: NULLS_AND_UNICODE_TRUNCATED_ROWS,
};
const PORT: PortSnapshot[] = [
  { ...FIXTURE.port[0], response: { kind: 'read', page: PAGE, source: 'server' } },
];
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Truncated DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'Truncated DB', 'green'),
  ),
  ...FIXTURE.control,
];

async function openTruncatedGrid(relaunch: Relaunch): Promise<UiPage> {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Truncated DB', 'green');
  await (await findRow(page, NULLS_PATH)).dblclick();
  return page;
}

test('a truncated cell says why it is cut', async ({ relaunch }) => {
  const page = await openTruncatedGrid(relaunch);
  await assertTooltipShows(page, gridCell(page, 3, 'big_text'), CUT_TIP);
});

test('copying a truncated cell announces the truncation', async ({ relaunch }) => {
  test.setTimeout(120_000);
  const page = await openTruncatedGrid(relaunch);
  await recordClipboard(page);
  const live = page.locator('[data-testid="app-live-region"]');
  const chord = await primaryChord(page, 'c');
  const grid = page.locator(`[data-testid="data-grid"] ${part('grid-focus')}`).first();

  await gridCell(page, 3, 'big_text').click();
  await grid.focus();
  await page.keyboard.press(chord);
  await expect(live).toContainText('64 kilobytes');
  await expect(live).toContainText('1 of these cells');

  await gridCell(page, 0, 'label').click();
  await grid.focus();
  await page.keyboard.press(chord);
  await expect(live).toHaveText('Copied selection');
});
