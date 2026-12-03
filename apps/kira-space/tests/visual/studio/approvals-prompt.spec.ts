import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../../ui/fixtures';
import { contract } from '../../ui/support/contract';
import { IPC } from '../../ui/support/ipcChannels';
import { settleFonts } from './support/settle';

// P715: a data review row resized taller.

const mask = (page: import('@playwright/test').Page) => [
  page.locator('[data-testid="approval-countdown"]'),
];

test('data review with a resized row', async ({ relaunch }) => {
  const [first] = contract<ApprovalItem[]>('dbmcp-preview', 'ApprovalsService.List');
  const held = contract<{ requestId: string; text: string }>(
    'dbmcp-preview',
    'DbMcpService.PendingResponse',
  );
  if (!first) throw new Error('contract has no item');
  const note =
    'A long note that wraps once its row is dragged taller, so the whole sentence reads without a popover.';
  const text = JSON.stringify({
    kind: 'tabular',
    columns: [
      { name: 'id', dataType: 'INTEGER', typeClass: 'number' },
      { name: 'note', dataType: 'TEXT', typeClass: 'text' },
    ],
    rows: [
      ['1', note],
      ['2', 'second'],
      ['3', 'third'],
    ],
    rowCount: 3,
    returned: 3,
    truncatedCells: 0,
  });
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.dbMcpPendingResponse, response: { ...held, text } },
      { channel: IPC.approvalsAnswer, response: answeredOk([first.id]) },
    ],
  });
  await page.setViewportSize({ width: 1400, height: 900 });
  await pushApprovals(page, [liveItem(first, 600, Date.now())]);
  const row = page.locator('[data-testid="db-mcp-preview-row"]').first();
  await expect(row).toBeVisible();
  const handle = row.locator('[data-testid="db-mcp-preview-row-resize"]').first();
  const box = await handle.boundingBox();
  if (!box) throw new Error('no handle');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2 + 50, { steps: 6 });
  await page.mouse.up();
  await page.mouse.move(0, 0);
  await settleFonts(page);
  await expect(page.locator('[data-testid="approvals-dialog"]')).toHaveScreenshot(
    'approvals-review-resized-row.png',
    { mask: mask(page) },
  );
});
