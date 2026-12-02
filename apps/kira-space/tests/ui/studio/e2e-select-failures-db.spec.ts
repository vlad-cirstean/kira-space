import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contract e2e-select-failures-db. Backend half: dbmcpflow TestE2ESelectFailuresDB, the same scenario. A
// failed select under review parks as a held item whose result view shows the failure and whose raw view
// still shows the rows; Send answers the item id. Every other failure's agent text says the query ran and
// whether its changes stay.

interface Held {
  requestId: string;
  text: string;
  raw: string;
  isError: boolean;
  keep: unknown[];
}
const SC = 'e2e-select-failures-db';
const item = () => contract<ApprovalItem[]>(SC, 'ApprovalsService.List#failed')[0] as ApprovalItem;
const held = () => contract<Held>(SC, 'DbMcpService.PendingResponse#failed');
const answer = () => contract<{ ids: string[] }>(SC, 'args:ApprovalsService.Answer#failed');
const mocks = () => [
  { channel: IPC.dbMcpPendingResponse, response: held() },
  { channel: IPC.approvalsAnswer, response: answeredOk(answer().ids) },
];

test('contract: the held failure shows its text and keeps the raw rows readable', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: mocks() });
  await pushApprovals(page, [liveItem(item())]);
  const result = page.locator('[data-testid="db-review-result"]');
  await expect(result).toContainText('boom held');
  await expect(page.locator('[data-testid="db-review-keep"]')).toHaveCount(0);
  await page.click('[data-testid="db-review-view-raw"]');
  const rows = page.locator('[data-testid="db-mcp-preview-row"]');
  // The fixture's notes table holds a third row by then, from the failed write case.
  await expect(rows).toHaveCount(3);
  await expect(rows.first()).toContainText('one');
  await expect(rows.nth(1)).toContainText('two');
  await page.click('[data-testid="db-review-view-result"]');
  await expect(result).toContainText('boom held');
});

test('contract: Send answers the item id', async ({ relaunch }) => {
  const it = item();
  const { window: page, control } = await relaunch({ control: mocks() });
  await pushApprovals(page, [liveItem(it)]);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

const FAILURES = ['readError', 'readTimeout', 'readOutput', 'writeError', 'ddlError'] as const;

test('contract: every failed select tells the agent the query ran and whether it changed anything', () => {
  for (const key of FAILURES) {
    const text = contract<string>(SC, `failureText:${key}`);
    expect(text).toContain('select failed:');
    expect(text).toContain('The query ran; its result is not returned.');
    expect(text.includes('Its changes stay. Do not rerun it.')).toBe(
      key.startsWith('write') || key.startsWith('ddl'),
    );
  }
});
