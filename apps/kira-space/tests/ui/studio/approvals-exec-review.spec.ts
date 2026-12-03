import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contract exec-review. Backend half: dbmcpflow TestExecReview and TestExecReviewKube. A curl or kubectl
// result held for review parks as an exec.response item; its text comes from the pending-response
// query, never the payload. The pre-run card offers "review the result" and carries the tick.

interface Held {
  requestId: string;
  text: string;
  isError: boolean;
}

const SC = 'exec-review';
const item = (key: string) => contract<ApprovalItem[]>(SC, `ApprovalsService.List#${key}`)[0];
const held = (key: string) => contract<Held>(SC, `DbMcpService.PendingResponse#${key}`);
const answerIds = (key: string) =>
  contract<{ ids: string[] }>(SC, `args:ApprovalsService.Answer#${key}`).ids;
const t = (id: string) => `[data-testid="${id}"]`;

const mocks = (key: string) => [
  { channel: IPC.dbMcpPendingResponse, response: held(key) },
  { channel: IPC.approvalsAnswer, response: answeredOk(answerIds(key)) },
];

test('contract: a held curl result shows what the agent gets and Send answers by id', async ({
  relaunch,
}) => {
  const it = item('curl');
  const { window: page, control } = await relaunch({ control: mocks('curl') });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('approval-operation'))).toContainText('Read result');
  await expect(page.locator(t('exec-review-result'))).toContainText('a@x.test');
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: true, options: null });
});

test('contract: a held kubectl result shows its output and Withhold answers with a deny', async ({
  relaunch,
}) => {
  const it = item('kubectl');
  const { window: page, control } = await relaunch({ control: mocks('kubectl') });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-review-result'))).toContainText('web-1');
  await page.click(`[data-testid="approval-deny-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: false, options: null });
});

test('contract: the run card offers the review tick and the answer carries it', async ({
  relaunch,
}) => {
  const it = item('reviewOffered');
  const answer = contract<{ ids: string[]; options: Record<string, unknown> }>(
    SC,
    'args:ApprovalsService.Answer#reviewOffered',
  );
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk(answer.ids) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await page.click(t('exec-approval-review-result'));
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: answer.ids, approve: true, options: answer.options });
});

test('contract: a held Secret read shows redacted values, never the originals', async ({
  relaunch,
}) => {
  const it = item('kubectl');
  const secret = contract<{ result: string }>('dbmcp-exec-kube', 'secretRedacted').result;
  const { window: page } = await relaunch({
    control: [
      {
        channel: IPC.dbMcpPendingResponse,
        response: { ...held('kubectl'), text: JSON.stringify({ exitCode: 0, stdout: secret }) },
      },
    ],
  });
  await pushApprovals(page, [liveItem(it)]);
  await expect(page.locator(t('exec-review-result'))).toContainText('<redacted>');
  await expect(page.locator(t('exec-review-result'))).not.toContainText('c3VwZXI=');
});
