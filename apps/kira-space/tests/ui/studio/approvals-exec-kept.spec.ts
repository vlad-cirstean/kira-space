import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';

// Contract approvals-exec-kept. Backend half: dbmcpflow TestExecKept. An exec curl that names a kept
// variable parks as an exec.run item whose payload lists the variable and where each reference sits: the
// card names it, shows its source and expiry, and marks the reference in the body.

const base = () =>
  contract<ApprovalItem[]>('approvals-exec-kept', 'ApprovalsService.List')[0] as ApprovalItem;
const card = (page: Page, it: ApprovalItem) =>
  page.locator(`[data-testid="approval-item-${it.id}"]`);

interface KeptPayload {
  request: { kept: { createdAt: string; expiresAt: string; [k: string]: unknown }[] };
  [k: string]: unknown;
}

/** The recorded item with real kept times: created 12 minutes ago, `leftSeconds` to expiry. */
function withTimes(it: ApprovalItem, leftSeconds: number) {
  const payload = structuredClone(it.payload) as KeptPayload;
  payload.request.kept = payload.request.kept.map((k) => ({
    ...k,
    createdAt: new Date(Date.now() - 12 * 60_000).toISOString(),
    expiresAt: new Date(Date.now() + leftSeconds * 1000).toISOString(),
  }));
  return liveItem({ ...it, payload });
}

test('contract: the card lists the variable with its source and expiry', async ({ relaunch }) => {
  const it = withTimes(base(), 2880);
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(c.locator('[data-testid="exec-approval-kept"]')).toHaveText('Uses: ids');
  await expect(c.locator('[data-testid="exec-approval-kept-expiring"]')).toHaveCount(0);
  const row = c.locator('[data-testid="exec-approval-kept-ids"]');
  await expect(row).toContainText('ids');
  await expect(row.locator('[data-testid="kept-expiry"]')).toContainText(/47m( \d+s)? left/);
  await row.locator('[data-testid="kept-name"]').hover();
  const tip = page.locator('[data-testid="kept-details"]');
  await expect(tip).toContainText('List of 2');
  await expect(tip).toContainText('Used in Body');
});

test('contract: the reference is marked in the JSON body', async ({ relaunch }) => {
  const it = withTimes(base(), 2880);
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const body = card(page, it).locator('[data-testid="api-approval-body-text"]');
  await expect(body.locator('.kira-ed-kept')).toHaveCount(1);
});

test('contract: a variable that expires before the card does is flagged', async ({ relaunch }) => {
  const it = withTimes(base(), 60);
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  await expect(card(page, it).locator('[data-testid="exec-approval-kept-expiring"]')).toHaveText(
    'Expires before you answer',
  );
});

test('contract: Manage temporary variables opens the settings view', async ({ relaunch }) => {
  const it = withTimes(base(), 2880);
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  await card(page, it).locator('[data-testid="exec-approval-kept-manage"]').click();
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();
  await expect(page.locator('[data-testid="settings-kept-retention"]')).toBeVisible();
});
