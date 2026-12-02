import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openSettings } from './support/settings';

// Contract e2e-settings-db. Backend half: dbmcpflow TestE2ESettingsDB, the same scenario. The cards parked
// while review turns on are answered by item id; what the agent then gets is the backend's to assert.

const SC = 'e2e-settings-db';
const first = (key: string) =>
  contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0] as ApprovalItem;
const answerArgs = (key: string) =>
  contract<{ ids: string[] }>(SC, `args:ApprovalsService.Answer#${key}`);

test('contract: the read card offers the review box and Approve answers the item id', async ({
  relaunch,
}) => {
  const it = first('step6');
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk(answerArgs('step6').ids) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator('[data-testid="db-mcp-approval-review-result"]')).toBeVisible();
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

for (const [key, what] of [['step6-held', 'a result held after review turned on']] as const) {
  test(`contract: ${what} is a db.response answered by its id`, async ({ relaunch }) => {
    const it = first(key);
    const { window: page, control } = await relaunch({
      control: [
        {
          channel: IPC.dbMcpPendingResponse,
          response: { requestId: 'r', text: '', raw: '', isError: false, keep: [] },
        },
        { channel: IPC.approvalsAnswer, response: answeredOk(answerArgs(key).ids) },
      ],
    });
    await pushApprovals(page, [liveItem(it)]);
    await page.click(`[data-testid="approval-approve-${it.id}"]`);
    await expect
      .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
      .toEqual({ ids: [it.id], approve: true, options: null });
  });
}
