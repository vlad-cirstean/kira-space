import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem } from '@workbench/testing/ui/approvals';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { FIXED_NOW, openPlan } from './support/adeV2';
import { seedApprovals } from './support/approvals';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The webview `offline` event flips TanStack's onlineManager. The network stays up, so a stall
// comes from TanStack.

const t = (id: string) => `[data-testid="${id}"]`;
const goOffline = (page: UiPage) => page.evaluate(() => window.dispatchEvent(new Event('offline')));

test('a raw mutation runs after the window goes offline', async ({ relaunch }) => {
  const [item] = contract<ApprovalItem[]>('approvals-space', 'ApprovalsService.List');
  if (!item) throw new Error('contract has no item');
  const it = liveItem(item, 1800, FIXED_NOW);
  const answer = contract<{ ids: string[] }>('approvals-space', 'args:ApprovalsService.Answer');
  const { window: page, control } = await openPlan(relaunch, [
    ...seedApprovals([it]),
    { channel: IPC.approvalsAnswer, response: answeredOk(answer.ids) },
  ]);
  await expect(page.locator(t('approvals-dialog'))).toBeVisible();
  await goOffline(page);
  await page.locator(t(`approval-approve-${it.id}`)).click();
  await expect.poll(() => calls(control, IPC.approvalsAnswer)).toHaveLength(1);
});
