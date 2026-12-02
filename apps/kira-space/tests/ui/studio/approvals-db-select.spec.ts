import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contracts dbmcp-query-select and dbmcp-query-select-kept. Backend half: dbmcpflow TestDbMcpQuerySelect and
// TestDbMcpQuerySelectKeep, the same scenarios. A run_query with a select parks as a db.query item carrying
// the filter: the card shows the statement that runs, then the select and the names it keeps, and the kept
// values the call reads.

interface FilterPayload {
  select?: string;
  keeps?: string[];
  kept: { createdAt: string; expiresAt: string; [k: string]: unknown }[];
}

const plain = () =>
  contract<ApprovalItem[]>('dbmcp-query-select', 'ApprovalsService.List')[0] as ApprovalItem;
const withKept = () =>
  contract<ApprovalItem[]>('dbmcp-query-select-kept', 'ApprovalsService.List')[0] as ApprovalItem;
const cardOf = (page: Page, it: ApprovalItem) =>
  page.locator(`[data-testid="approval-item-${it.id}"]`);

/** The recorded kept item with real kept times: created 12 minutes ago, 48 minutes left. */
function keptItem() {
  const it = withKept();
  const payload = structuredClone(it.payload) as unknown as FilterPayload;
  payload.kept = payload.kept.map((k) => ({
    ...k,
    createdAt: new Date(Date.now() - 12 * 60_000).toISOString(),
    expiresAt: new Date(Date.now() + 2880 * 1000).toISOString(),
  }));
  return liveItem({ ...it, payload: payload as unknown as ApprovalItem['payload'] });
}

test('contract: the card shows the select next to the statement that runs', async ({
  relaunch,
}) => {
  const it = plain();
  const payload = it.payload as unknown as FilterPayload;
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  const card = cardOf(page, it);
  await expect(card.locator('[data-testid="approval-fact"]')).toHaveCount(0);
  await expect(card.locator('[data-testid="db-mcp-approval-statement"]')).toBeVisible();
  await expect(card.locator('[data-testid="db-approval-box-select"]')).toBeVisible();
  await expect(card.locator('[data-testid="db-approval-select"]')).toHaveText(
    payload.select as string,
  );
  await expect(card.locator('[data-testid="db-approval-keeps"]')).toHaveCount(0);
});

test('contract: Send answers the item id', async ({ relaunch }) => {
  const it = plain();
  const answer = contract<{ ids: string[] }>('dbmcp-query-select', 'args:ApprovalsService.Answer');
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk(answer.ids) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

test('contract: a call that reads and keeps values lists both and the names it sets', async ({
  relaunch,
}) => {
  const it = keptItem();
  const payload = it.payload as unknown as FilterPayload;
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const card = cardOf(page, it);
  await expect(card.locator('[data-testid="db-approval-kept"]')).toHaveText('Uses: ids');
  await expect(card.locator('[data-testid="db-approval-kept-writes"]')).toHaveText(
    `Sets: ${(payload.keeps ?? []).join(', ')}`,
  );
  const row = card.locator('[data-testid="db-approval-kept-ids"]');
  await expect(row.locator('[data-testid="kept-value-preview"]')).toContainText(/1,\s*2/);
  await row.locator('[data-testid="kept-name"]').hover();
  await expect(page.locator('[data-testid="kept-details"]')).toContainText('Used in');
  await expect(card.locator('[data-testid="db-approval-keeps"]')).toHaveText(
    (payload.keeps ?? []).join(', '),
  );
  await expect(card.locator('[data-testid="db-approval-select"]')).toHaveText(
    payload.select as string,
  );
});
