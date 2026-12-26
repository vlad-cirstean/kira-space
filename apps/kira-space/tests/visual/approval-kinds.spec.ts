// Approval cards no other spec pictures, for the look compare. No committed picture.
import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, look, studioTest, test } from '../ui/fixtures';
import { FIXED_NOW, openPlan } from '../ui/support/adeV2';
import { seedApprovals } from '../ui/support/approvals';
import { contract } from '../ui/support/contract';
import { settleFonts } from './studio/support/settle';

const first = (name: string, key = 'ApprovalsService.List'): ApprovalItem => {
  const [item] = contract<ApprovalItem[]>(name, key);
  if (!item) throw new Error('contract has no item');
  return item;
};

async function card(page: Page, item: ApprovalItem, name: string): Promise<void> {
  const dialog = page.locator('[data-testid="approvals-dialog"]');
  await expect(dialog.locator(`[data-testid="approval-item-${item.id}"]`)).toBeVisible();
  await settleFonts(page);
  const mask = [page.locator('[data-testid="approval-countdown"]')];
  await look(dialog, `${name}.png`, { picture: false, mask });
  await dialog.locator('[data-testid="approval-details-toggle"]').click();
  await expect(dialog.locator('[data-testid="approval-origin"]')).toBeVisible();
  await page.mouse.move(0, 0);
  await settleFonts(page);
  await look(dialog, `${name}-details.png`, { picture: false, mask });
}

for (const [name, fixture] of [
  ['db-exemption', 'approvals-exemption'],
  ['script-run', 'dbmcp-approval-script'],
] as const) {
  studioTest(`${name} card`, async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: [] });
    await page.setViewportSize({ width: 1400, height: 900 });
    const item = liveItem(first(fixture), 600, Date.now());
    await pushApprovals(page, [item]);
    await card(page, item, name);
  });
}

for (const [name, fixture, key] of [
  ['task-create', 'ade-orchestrator', 'ApprovalsService.List#taskCreate'],
  ['worktree-prepare', 'ade-worktree-prepare', 'ApprovalsService.List#worktreePrepare'],
] as const) {
  test(`${name} card`, async ({ relaunch }) => {
    const item = liveItem(first(fixture, key), 1800, FIXED_NOW);
    const { window: page } = await openPlan(relaunch, seedApprovals([item]));
    await page.setViewportSize({ width: 1400, height: 900 });
    await card(page, item, name);
  });
}
