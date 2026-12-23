import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect } from '@workbench/testing/ui/driver/expect';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';

// Contract dbmcp-approval-mode; backend half dbmcpflow TestDbMcpModeTightenOnly. A SELECT declared
// write parks for approval.

test('contract: a declared write that looks like a read shows the mismatch', async ({
  relaunch,
}) => {
  const [item] = contract<ApprovalItem[]>('dbmcp-approval-mode', 'ApprovalsService.List');
  if (!item) throw new Error('contract has no item');
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [liveItem(item)]);

  const card = page.locator(`[data-testid="approval-item-${item.id}"]`);
  await expect(card).toBeVisible();
  await expect(card.locator('[data-testid="approval-operation"]')).toHaveText('Write');
  await expect(card.locator('[data-testid="db-mcp-approval-declared-higher"]')).toHaveText(
    'Looks like read',
  );
});

test('a read item that is read carries no mismatch tag', async ({ relaunch }) => {
  const [base] = contract<ApprovalItem[]>('dbmcp-approval-mode', 'ApprovalsService.List');
  if (!base) throw new Error('contract has no item');
  const payload = {
    ...(base.payload as object),
    mode: 'read',
    detected: 'read',
    enforcement: 'app',
  };
  const item = {
    ...base,
    operation: { ...base.operation, class: 'read', tone: 'neutral' as const },
    payload,
  };
  const { window: page } = await relaunch({ control: [] });
  await pushApprovals(page, [liveItem(item)]);

  const card = page.locator(`[data-testid="approval-item-${item.id}"]`);
  await expect(card.locator('[data-testid="db-mcp-approval-declared-higher"]')).toHaveCount(0);
});
