import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contract e2e-exec-review-chain. Backend half: dbmcpflow TestE2EExecReviewChain. An exec call parks
// for approval, runs, then its result parks for review: the review lists what the run will keep, Send
// answers by id and Withhold answers deny.

const SC = 'e2e-exec-review-chain';
const item = (key: string) =>
  contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0] as ApprovalItem;
const answer = (key: string) =>
  contract<{ ids: string[]; approve: boolean; options: unknown }>(
    SC,
    `args:ApprovalsService.Answer#${key}`,
  );
const held = () =>
  contract<{ requestId: string; text: string; keep: { name: string }[] }>(
    SC,
    'DbMcpService.PendingResponse#review',
  );
const t = (id: string) => `[data-testid="${id}"]`;

test('contract: the run card names the call and Send answers by id', async ({ relaunch }) => {
  const it = item('card');
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk(answer('card').ids) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(`[data-testid="approval-item-${it.id}"]`)).toContainText('POST');
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual(answer('card'));
});

test('contract: the review lists what the run keeps; Send answers by id', async ({ relaunch }) => {
  const it = item('review');
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.dbMcpPendingResponse, response: held() },
      { channel: IPC.approvalsAnswer, response: answeredOk(answer('send').ids) },
    ],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-review-result'))).toContainText('"output"');
  await expect(page.locator(t('exec-review-keep-domains'))).toBeVisible();
  const filters = it.payload as unknown as { select: string; keeps: string[] };
  await expect(page.locator(t('exec-review-approval-select'))).toHaveText(filters.select);
  await expect(page.locator(t('exec-review-approval-keeps'))).toHaveText(filters.keeps.join(', '));
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

test('contract: Withhold answers deny and nothing is kept', async ({ relaunch }) => {
  const it = item('review');
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.dbMcpPendingResponse, response: held() },
      { channel: IPC.approvalsAnswer, response: answeredOk([it.id]) },
    ],
  });
  await pushApprovals(page, [liveItem(it)]);
  await page.click(`[data-testid="approval-deny-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: false, options: null });
});
