import type { Page } from '@playwright/test';
import { expect } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { studioTest as test } from '../../ui/fixtures';
import { contract } from '../../ui/support/contract';
import { IPC } from '../../ui/support/ipcChannels';
import { settleFonts } from './support/settle';

// The exec result review and the run card's review option. Contract exec-review.

const SC = 'exec-review';
const execItem = (key: string) =>
  contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0] as ApprovalItem;
const execHeld = (key: string) =>
  contract<Record<string, unknown>>(SC, `DbMcpService.PendingResponse#${key}`);

async function showExec(page: Page, key: string, ready: string): Promise<void> {
  await page.setViewportSize({ width: 1400, height: 900 });
  await pushApprovals(page, [liveItem(execItem(key), 600, Date.now())]);
  await expect(page.locator(`[data-testid="${ready}"]`).first()).toBeVisible();
  await settleFonts(page);
}
const dialog = (page: Page) => page.locator('[data-testid="approvals-dialog"]');
const mask = (page: Page) => [page.locator('[data-testid="approval-countdown"]')];
const pending = (key: string) => [{ channel: IPC.dbMcpPendingResponse, response: execHeld(key) }];

test('exec run offers the review option', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: [] });
  await showExec(page, 'reviewOffered', 'exec-approval-review-result');
  await expect(dialog(page)).toHaveScreenshot('approvals-exec-run-review-option.png', {
    mask: mask(page),
  });
});

test('exec curl result review', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: pending('curl') });
  await showExec(page, 'curl', 'exec-review-result');
  await expect(dialog(page)).toHaveScreenshot('approvals-exec-review-curl.png', {
    mask: mask(page),
  });
});

test('exec kubectl result review', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: pending('kubectl') });
  await showExec(page, 'kubectl', 'exec-review-result');
  await expect(dialog(page)).toHaveScreenshot('approvals-exec-review-kubectl.png', {
    mask: mask(page),
  });
});
