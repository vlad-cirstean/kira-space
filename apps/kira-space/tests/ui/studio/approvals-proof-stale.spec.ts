import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contract proof-approve-stale. Backend half: proofflow TestProofApproveRefusesChangedEdit, the
// same scenario.

const SC = 'proof-approve-stale';

test('contract: approving names the shown edit and a refused answer stays on the card', async ({
  relaunch,
}) => {
  const it = contract<ApprovalItem[]>(SC, 'ApprovalsService.List')[0] as ApprovalItem;
  const refused = contract<{ id: string; code: string; error: string }[]>(
    SC,
    'ApprovalsService.Answer',
  );
  const token = (it.payload as { token: string }).token;
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: refused }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: { [it.id]: { token } } });
  await expect(page.locator('[data-testid="approval-error"]')).toHaveText(refused[0]?.error ?? '');
  await expect(page.locator(`[data-testid="approval-approve-${it.id}"]`)).toBeVisible();
});
