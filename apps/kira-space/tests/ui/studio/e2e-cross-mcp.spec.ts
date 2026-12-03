import type { ApprovalItem } from '@shared/domain/approvals';
import { pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { withTimes } from './support/keptTimes';

// Contract e2e-cross-mcp. Backend half: dbmcpflow TestE2ECrossMcp. Rows kept by a SQL script fill an exec
// curl body and the card names the statement. The refusals of the backend (an exec keep, a secret or a typed
// value never reaches SQL) have no card, so there is nothing to render for them.

const SC = 'e2e-cross-mcp';
const item = (key: string) =>
  contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0] as ApprovalItem;

test('contract: an exec request that fills its body from SQL rows shows the statement that kept them', async ({
  relaunch,
}) => {
  const it = withTimes(item('sqlToExec'));
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const c = page.locator(`[data-testid="approval-item-${it.id}"]`);
  await expect(c.locator('[data-testid="exec-approval-kept"]')).toHaveText('Uses: bodies');
  const row = c.locator('[data-testid="exec-approval-kept-bodies"]');
  await row.locator('[data-testid="kept-name"]').hover();
  await expect(page.locator('[data-testid="kept-details"]')).toContainText('List of 3');
  await expect(page.locator('[data-testid="kept-details"]')).toContainText('notes db: select');
  await expect(row.locator('[data-testid="kept-value-preview"]')).toContainText('big');
  await expect(c.locator('[data-testid="api-approval-body-text"] .kira-ed-kept')).toHaveCount(1);
});
