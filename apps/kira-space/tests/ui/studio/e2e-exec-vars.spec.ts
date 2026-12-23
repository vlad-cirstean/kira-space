import type { ApprovalItem } from '@shared/domain/approvals';
import { pushApprovals } from '@workbench/testing/ui/approvals';
import { expect } from '@workbench/testing/ui/driver/expect';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { withTimes } from './support/keptTimes';

// Contract e2e-exec-vars; backend half dbmcpflow TestE2EExecVars. A curl reads a plain and a secret
// variable; the card shows no secret.

const SC = 'e2e-exec-vars';
const item = () => contract<ApprovalItem[]>(SC, 'ApprovalsService.List#curl')[0] as ApprovalItem;

test('contract: the card lists the plain and the secret variable and marks the reference', async ({
  relaunch,
}) => {
  const it = withTimes(item());
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const c = page.locator(`[data-testid="approval-item-${it.id}"]`);
  await expect(c.locator('[data-testid="exec-approval-kept"]')).toContainText('region');
  await expect(c.locator('[data-testid="exec-approval-kept"]')).toContainText('sig');
  const plain = c.locator('[data-testid="exec-approval-kept-region"]');
  await expect(plain.locator('[data-testid="kept-value-preview"]')).toContainText('eu');
  const secret = c.locator('[data-testid="exec-approval-kept-sig"]');
  await expect(secret.locator('[data-testid="kept-value-secret"]')).toBeVisible();
  await expect(page.locator('body')).not.toContainText('sig-eu-7Q2');
});
