import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect } from '@workbench/testing/ui/driver/expect';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { withTimes } from './support/keptTimes';

// Contract e2e-exec-kube-select; backend half dbmcpflow TestE2EExecKubeSelect. A kubectl read
// narrowed with select and kept, then curled.

const SC = 'e2e-exec-kube-select';
const item = (key: string) =>
  contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0] as ApprovalItem;

test('contract: the kubectl card shows the select filter and the name it keeps', async ({
  relaunch,
}) => {
  const it = liveItem(item('list'));
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const c = page.locator(`[data-testid="approval-item-${it.id}"]`);
  await expect(c.locator('[data-testid="exec-approval-keeps"]')).toContainText('pod');
  await expect(c.locator('[data-testid="exec-approval-select"]')).toContainText('.items');
});

test('contract: the curl card shows the kept pod as a secret without its value', async ({
  relaunch,
}) => {
  const it = withTimes(item('curl'));
  const { window: page } = await relaunch({});
  await pushApprovals(page, [it]);
  const c = page.locator(`[data-testid="approval-item-${it.id}"]`);
  const row = c.locator('[data-testid="exec-approval-kept-pod"]');
  await expect(row.locator('[data-testid="kept-kind-secret"]')).toBeVisible();
  await expect(row.locator('[data-testid="kept-value-secret"]')).toBeVisible();
  await expect(page.locator('body')).not.toContainText('web-1');
});
