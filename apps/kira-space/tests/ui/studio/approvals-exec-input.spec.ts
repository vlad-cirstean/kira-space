import type { Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { answeredOk, liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';

// Contract approvals-exec-input. Backend half: dbmcpflow TestExecInput. A curl that declares an input
// parks with a field for it: Send waits until it is filled, the typed value rides the approve answer
// only, and the page keeps no copy. A value Kira already holds shows as supplied and may be replaced.

const TYPED = 'typed-secret-value-42';
const item = (key = '') =>
  contract<ApprovalItem[]>(
    'approvals-exec-input',
    `ApprovalsService.List${key}`,
  )[0] as ApprovalItem;
const card = (page: Page, it: ApprovalItem) =>
  page.locator(`[data-testid="approval-item-${it.id}"]`);

function storedItem() {
  const it = item('#stored');
  const payload = structuredClone(it.payload) as {
    request: { inputs: Record<string, unknown>[] };
  };
  payload.request.inputs = payload.request.inputs.map((k) => ({
    ...k,
    createdAt: new Date(Date.now() - 5 * 60_000).toISOString(),
    expiresAt: new Date(Date.now() + 50 * 60_000).toISOString(),
  }));
  return liveItem({ ...it, payload });
}

test('contract: the card asks for the value and holds Send until it is typed', async ({
  relaunch,
}) => {
  const it = item();
  const { window: page } = await relaunch({});
  await pushApprovals(page, [liveItem(it)]);
  const c = card(page, it);
  await expect(c.locator('[data-testid="api-approval-input-apikey"]')).toContainText('apikey');
  const field = page.locator('[data-testid="api-input-apikey"]');
  await expect(field).toHaveAttribute('type', 'password');
  const approve = page.locator(`[data-testid="approval-approve-${it.id}"]`);
  await expect(approve).toBeDisabled();
  await field.fill('   ');
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(approve).toBeDisabled();
  await field.fill(TYPED);
  await expect(approve).toBeEnabled();
  await expect(c.locator('[data-testid="exec-approval-box-inputs"]')).toBeVisible();
});

test('contract: Send carries the typed value with the answer; the page keeps no copy', async ({
  relaunch,
}) => {
  const it = item();
  const answer = contract<{ ids: string[]; options: Record<string, unknown> }>(
    'approvals-exec-input',
    'args:ApprovalsService.Answer',
  );
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk(answer.ids) }],
  });
  const logs: string[] = [];
  page.on('console', (m) => logs.push(m.text()));
  await pushApprovals(page, [liveItem(it)]);
  await page.locator('[data-testid="api-input-apikey"]').fill(TYPED);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: answer.ids, approve: true, options: answer.options });
  await expect(page.locator('body')).not.toContainText(TYPED);
  expect(logs.filter((l) => l.includes(TYPED))).toEqual([]);
});

test('contract: Deny never carries the value', async ({ relaunch }) => {
  const it = item();
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk([it.id]) }],
  });
  await pushApprovals(page, [liveItem(it)]);
  await page.locator('[data-testid="api-input-apikey"]').fill(TYPED);
  await page.click(`[data-testid="approval-deny-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({ ids: [it.id], approve: false, options: null });
});

test('contract: a held value needs no typing and a new value replaces it', async ({ relaunch }) => {
  const it = storedItem();
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.approvalsAnswer, response: answeredOk([it.id]) }],
  });
  await pushApprovals(page, [it]);
  const c = card(page, it);
  await expect(page.locator(`[data-testid="approval-approve-${it.id}"]`)).toBeEnabled();
  await c
    .locator('[data-testid="api-approval-input-replace"] [data-slot="collapsible-trigger"]')
    .click();
  await page.locator('[data-testid="api-input-apikey"]').fill(TYPED);
  await page.click(`[data-testid="approval-approve-${it.id}"]`);
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.approvalsAnswer)?.args)
    .toEqual({
      ids: [it.id],
      approve: true,
      options: { [it.id]: { inputs: { apikey: TYPED } } },
    });
});
